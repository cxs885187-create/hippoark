from __future__ import annotations

from pathlib import Path
from uuid import uuid4

from sqlalchemy import Engine, inspect, text
from sqlalchemy.orm import Session

try:
    from .models import Interaction, RecordingUploadSession, Subject
    from .services import transcribe_audio
    from .storage import get_audio_storage, guess_content_type, sanitize_path_segment
except ImportError:
    from models import Interaction, RecordingUploadSession, Subject
    from services import transcribe_audio
    from storage import get_audio_storage, guess_content_type, sanitize_path_segment


def migrate_audio_schema(engine: Engine) -> None:
    inspector = inspect(engine)
    if not inspector.has_table("interactions"):
        return

    existing_columns = {column["name"] for column in inspector.get_columns("interactions")}
    statements: list[str] = []
    if "audio_storage_key" not in existing_columns:
        statements.append("ALTER TABLE interactions ADD COLUMN audio_storage_key VARCHAR(512)")
    if "audio_storage_backend" not in existing_columns:
        statements.append("ALTER TABLE interactions ADD COLUMN audio_storage_backend VARCHAR(32)")
    if "audio_size_bytes" not in existing_columns:
        statements.append("ALTER TABLE interactions ADD COLUMN audio_size_bytes INTEGER")
    if "recording_session_id" not in existing_columns:
        statements.append("ALTER TABLE interactions ADD COLUMN recording_session_id VARCHAR(64)")

    if not statements:
        return

    with engine.begin() as connection:
        for statement in statements:
            connection.execute(text(statement))


def normalize_audio_filename(filename: str | None, fallback_stem: str = "recording") -> str:
    raw_name = (filename or "").strip()
    if not raw_name:
        return f"{fallback_stem}.webm"
    path = Path(raw_name)
    stem = sanitize_path_segment(path.stem or fallback_stem)
    suffix = path.suffix or ".webm"
    return f"{stem}{suffix}"


def build_subject_storage_prefix(subject: Subject, session_id: str) -> str:
    return f"subjects/{sanitize_path_segment(subject.code)}/{session_id}"


def build_chunk_storage_key(subject: Subject, session_id: str, chunk_index: int) -> str:
    return f"{build_subject_storage_prefix(subject, session_id)}/chunks/{chunk_index:04d}.webm"


def build_final_storage_key(subject: Subject, interaction_id: int, filename: str) -> str:
    normalized = normalize_audio_filename(filename, fallback_stem=f"interaction-{interaction_id}")
    return f"subjects/{sanitize_path_segment(subject.code)}/interactions/{interaction_id}/{normalized}"


def create_recording_session(
    db: Session,
    subject: Subject,
    audio_filename: str | None,
    audio_mime: str | None,
) -> RecordingUploadSession:
    session_id = uuid4().hex
    session = RecordingUploadSession(
        id=session_id,
        subject_id=subject.id,
        status="uploading",
        storage_prefix=build_subject_storage_prefix(subject, session_id),
        audio_mime=audio_mime,
        audio_filename=normalize_audio_filename(audio_filename),
    )
    db.add(session)
    db.commit()
    db.refresh(session)
    return session


def get_recording_session_or_404(db: Session, session_id: str, subject_id: int) -> RecordingUploadSession:
    session = db.get(RecordingUploadSession, session_id)
    if session is None or session.subject_id != subject_id:
        raise LookupError("未找到对应录音上传会话。")
    return session


def store_recording_chunk(
    db: Session,
    session: RecordingUploadSession,
    subject: Subject,
    chunk_index: int,
    audio_chunk: bytes,
) -> str:
    storage = get_audio_storage()
    chunk_key = build_chunk_storage_key(subject, session.id, chunk_index)
    storage.save_bytes(chunk_key, audio_chunk, session.audio_mime or "audio/webm")
    session.chunk_count = max(session.chunk_count, chunk_index + 1)
    session.total_bytes += len(audio_chunk)
    db.commit()
    return chunk_key


def finalize_recording_session(
    db: Session,
    session: RecordingUploadSession,
    subject: Subject,
    expected_chunk_count: int,
) -> Interaction:
    if session.finalized_interaction_id is not None:
        interaction = db.get(Interaction, session.finalized_interaction_id)
        if interaction is not None:
            return interaction

    if expected_chunk_count <= 0:
        raise ValueError("录音分段数量无效。")

    storage = get_audio_storage()
    chunk_keys = [build_chunk_storage_key(subject, session.id, index) for index in range(expected_chunk_count)]
    missing_keys = [key for key in chunk_keys if not storage.exists(key)]
    if missing_keys:
        raise ValueError("部分录音分段尚未上传完成，请稍后重试。")

    combined_audio = b"".join(storage.read_bytes(key) for key in chunk_keys)
    if not combined_audio:
        raise ValueError("未读取到有效录音内容。")

    interaction = Interaction(
        subject_id=subject.id,
        speaker="elder",
        kind="recording",
        status="pending",
        audio_mime=session.audio_mime or guess_content_type(session.audio_filename or "recording.webm"),
        audio_filename=session.audio_filename or "recording.webm",
        recording_session_id=session.id,
    )
    db.add(interaction)
    db.commit()
    db.refresh(interaction)

    final_key = build_final_storage_key(subject, interaction.id, interaction.audio_filename or "recording.webm")
    storage.save_bytes(final_key, combined_audio, interaction.audio_mime)
    interaction.audio_storage_key = final_key
    interaction.audio_storage_backend = storage.backend_name
    interaction.audio_size_bytes = len(combined_audio)

    try:
        transcript, redaction_hit = transcribe_audio(
            audio_bytes=combined_audio,
            filename=interaction.audio_filename or "recording.webm",
            mime_type=interaction.audio_mime,
        )
        interaction.status = "transcribed"
        interaction.transcript = transcript
        interaction.redaction_hit = redaction_hit
    except Exception as exc:
        interaction.status = "error"
        interaction.transcript = str(exc)

    session.status = "completed"
    session.finalized_interaction_id = interaction.id
    db.commit()
    db.refresh(interaction)

    storage.delete_many(chunk_keys)
    return interaction


def replace_interaction_audio(
    db: Session,
    interaction: Interaction,
    subject: Subject,
    audio_bytes: bytes,
    audio_filename: str | None,
    audio_mime: str | None,
) -> Interaction:
    storage = get_audio_storage()
    interaction.audio_filename = normalize_audio_filename(audio_filename, fallback_stem=f"interaction-{interaction.id}")
    interaction.audio_mime = audio_mime or guess_content_type(interaction.audio_filename)
    final_key = build_final_storage_key(subject, interaction.id, interaction.audio_filename)
    storage.save_bytes(final_key, audio_bytes, interaction.audio_mime)

    interaction.audio_storage_key = final_key
    interaction.audio_storage_backend = storage.backend_name
    interaction.audio_size_bytes = len(audio_bytes)
    interaction.audio_data = None

    transcript, redaction_hit = transcribe_audio(
        audio_bytes=audio_bytes,
        filename=interaction.audio_filename,
        mime_type=interaction.audio_mime,
    )
    interaction.transcript = transcript
    interaction.status = "transcribed"
    interaction.redaction_hit = redaction_hit
    db.commit()
    db.refresh(interaction)
    return interaction


def interaction_has_audio(interaction: Interaction) -> bool:
    return bool(interaction.audio_storage_key or interaction.audio_data)


def load_interaction_audio(interaction: Interaction) -> tuple[bytes, str, str]:
    if interaction.audio_storage_key:
        storage = get_audio_storage()
        return (
            storage.read_bytes(interaction.audio_storage_key),
            interaction.audio_mime or "audio/webm",
            interaction.audio_filename or "recording.webm",
        )
    if interaction.audio_data:
        return (
            interaction.audio_data,
            interaction.audio_mime or "audio/webm",
            interaction.audio_filename or "recording.webm",
        )
    raise FileNotFoundError("该交互没有音频。")
