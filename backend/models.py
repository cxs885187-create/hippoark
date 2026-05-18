from __future__ import annotations

from datetime import datetime

from sqlalchemy import JSON, Boolean, DateTime, ForeignKey, Integer, LargeBinary, String, Text, UniqueConstraint, func
from sqlalchemy.orm import Mapped, mapped_column, relationship

try:
    from .database import Base
except ImportError:
    from database import Base


class Researcher(Base):
    __tablename__ = "researchers"

    id: Mapped[int] = mapped_column(primary_key=True, autoincrement=True)
    username: Mapped[str] = mapped_column(String(64), unique=True, index=True)
    password_hash: Mapped[str] = mapped_column(String(256))
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), server_default=func.now())


class Subject(Base):
    __tablename__ = "subjects"

    id: Mapped[int] = mapped_column(primary_key=True, autoincrement=True)
    code: Mapped[str] = mapped_column(String(32), unique=True, index=True)
    display_name: Mapped[str] = mapped_column(String(64))
    is_active: Mapped[bool] = mapped_column(Boolean, default=False, nullable=False)
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), server_default=func.now())
    updated_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True),
        server_default=func.now(),
        onupdate=func.now(),
    )

    interactions: Mapped[list["Interaction"]] = relationship(
        back_populates="subject",
        cascade="all, delete-orphan",
    )
    assets: Mapped[list["AssetSnapshot"]] = relationship(
        back_populates="subject",
        cascade="all, delete-orphan",
    )


class Interaction(Base):
    __tablename__ = "interactions"

    id: Mapped[int] = mapped_column(primary_key=True, autoincrement=True)
    subject_id: Mapped[int] = mapped_column(ForeignKey("subjects.id", ondelete="CASCADE"), index=True)
    speaker: Mapped[str] = mapped_column(String(16))
    kind: Mapped[str] = mapped_column(String(32), default="message")
    status: Mapped[str] = mapped_column(String(32), default="completed")
    transcript: Mapped[str | None] = mapped_column(Text, nullable=True)
    audio_data: Mapped[bytes | None] = mapped_column(LargeBinary, nullable=True)
    audio_mime: Mapped[str | None] = mapped_column(String(64), nullable=True)
    audio_filename: Mapped[str | None] = mapped_column(String(128), nullable=True)
    audio_storage_key: Mapped[str | None] = mapped_column(String(512), nullable=True)
    audio_storage_backend: Mapped[str | None] = mapped_column(String(32), nullable=True)
    audio_size_bytes: Mapped[int | None] = mapped_column(Integer, nullable=True)
    recording_session_id: Mapped[str | None] = mapped_column(String(64), nullable=True)
    redaction_hit: Mapped[bool] = mapped_column(Boolean, default=False, nullable=False)
    source_interaction_id: Mapped[int | None] = mapped_column(
        ForeignKey("interactions.id", ondelete="SET NULL"),
        nullable=True,
    )
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), server_default=func.now(), index=True)
    updated_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True),
        server_default=func.now(),
        onupdate=func.now(),
    )

    subject: Mapped[Subject] = relationship(back_populates="interactions")


class RecordingUploadSession(Base):
    __tablename__ = "recording_upload_sessions"

    id: Mapped[str] = mapped_column(String(64), primary_key=True)
    subject_id: Mapped[int] = mapped_column(ForeignKey("subjects.id", ondelete="CASCADE"), index=True)
    status: Mapped[str] = mapped_column(String(24), default="uploading", nullable=False)
    storage_prefix: Mapped[str] = mapped_column(String(512))
    audio_mime: Mapped[str | None] = mapped_column(String(64), nullable=True)
    audio_filename: Mapped[str | None] = mapped_column(String(128), nullable=True)
    chunk_count: Mapped[int] = mapped_column(Integer, default=0, nullable=False)
    total_bytes: Mapped[int] = mapped_column(Integer, default=0, nullable=False)
    finalized_interaction_id: Mapped[int | None] = mapped_column(
        ForeignKey("interactions.id", ondelete="SET NULL"),
        nullable=True,
    )
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), server_default=func.now(), index=True)
    updated_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True),
        server_default=func.now(),
        onupdate=func.now(),
    )


class AssetSnapshot(Base):
    __tablename__ = "asset_snapshots"

    id: Mapped[int] = mapped_column(primary_key=True, autoincrement=True)
    subject_id: Mapped[int] = mapped_column(ForeignKey("subjects.id", ondelete="CASCADE"), index=True)
    source_interaction_id: Mapped[int | None] = mapped_column(
        ForeignKey("interactions.id", ondelete="SET NULL"),
        nullable=True,
    )
    payload_json: Mapped[dict] = mapped_column(JSON)
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), server_default=func.now(), index=True)

    subject: Mapped[Subject] = relationship(back_populates="assets")


class MobileReleaseHistory(Base):
    __tablename__ = "mobile_release_history"

    id: Mapped[int] = mapped_column(primary_key=True, autoincrement=True)
    app_role: Mapped[str] = mapped_column(String(16), index=True)
    platform: Mapped[str] = mapped_column(String(16), index=True)
    channel: Mapped[str] = mapped_column(String(16), index=True)
    version_name: Mapped[str] = mapped_column(String(32))
    build_number: Mapped[int] = mapped_column(Integer)
    store_url: Mapped[str | None] = mapped_column(Text, nullable=True)
    notes: Mapped[str | None] = mapped_column(Text, nullable=True)
    status: Mapped[str] = mapped_column(String(16), default="draft", nullable=False)
    published_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True), nullable=True, index=True)
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), server_default=func.now(), index=True)
    updated_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True),
        server_default=func.now(),
        onupdate=func.now(),
    )


class MobileReleasePolicy(Base):
    __tablename__ = "mobile_release_policy"
    __table_args__ = (
        UniqueConstraint("app_role", "platform", "channel", name="uq_mobile_release_policy_target"),
    )

    id: Mapped[int] = mapped_column(primary_key=True, autoincrement=True)
    app_role: Mapped[str] = mapped_column(String(16), index=True)
    platform: Mapped[str] = mapped_column(String(16), index=True)
    channel: Mapped[str] = mapped_column(String(16), index=True)
    latest_version_name: Mapped[str] = mapped_column(String(32), default="", nullable=False)
    latest_build_number: Mapped[int] = mapped_column(Integer, default=0, nullable=False)
    minimum_version_name: Mapped[str] = mapped_column(String(32), default="", nullable=False)
    minimum_build_number: Mapped[int] = mapped_column(Integer, default=0, nullable=False)
    update_mode: Mapped[str] = mapped_column(String(16), default="none", nullable=False)
    title: Mapped[str] = mapped_column(String(120), default="Update available", nullable=False)
    message: Mapped[str] = mapped_column(
        Text,
        default="Install the latest version to keep HippoArk running smoothly.",
        nullable=False,
    )
    store_url: Mapped[str | None] = mapped_column(Text, nullable=True)
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), server_default=func.now(), index=True)
    updated_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True),
        server_default=func.now(),
        onupdate=func.now(),
    )
