from __future__ import annotations

import mimetypes
import re
from functools import lru_cache
from pathlib import Path

import boto3
from botocore.client import Config as BotoConfig

try:
    from .config import (
        AUDIO_STORAGE_BACKEND,
        AUDIO_STORAGE_LOCAL_DIR,
        R2_ACCESS_KEY_ID,
        R2_BUCKET_NAME,
        R2_ENDPOINT,
        R2_REGION,
        R2_SECRET_ACCESS_KEY,
    )
except ImportError:
    from config import (
        AUDIO_STORAGE_BACKEND,
        AUDIO_STORAGE_LOCAL_DIR,
        R2_ACCESS_KEY_ID,
        R2_BUCKET_NAME,
        R2_ENDPOINT,
        R2_REGION,
        R2_SECRET_ACCESS_KEY,
    )


SAFE_PATH_SEGMENT = re.compile(r"[^a-zA-Z0-9._-]+")


def sanitize_path_segment(value: str) -> str:
    cleaned = SAFE_PATH_SEGMENT.sub("-", value.strip())
    cleaned = cleaned.strip("-._")
    return cleaned or "unknown"


class AudioStorage:
    backend_name = "unknown"

    def save_bytes(self, key: str, payload: bytes, content_type: str | None = None) -> None:
        raise NotImplementedError

    def read_bytes(self, key: str) -> bytes:
        raise NotImplementedError

    def delete_many(self, keys: list[str]) -> None:
        raise NotImplementedError

    def exists(self, key: str) -> bool:
        raise NotImplementedError


class LocalAudioStorage(AudioStorage):
    backend_name = "local"

    def __init__(self, root_dir: Path) -> None:
        self.root_dir = root_dir
        self.root_dir.mkdir(parents=True, exist_ok=True)

    def _resolve(self, key: str) -> Path:
        return self.root_dir / key

    def save_bytes(self, key: str, payload: bytes, content_type: str | None = None) -> None:
        target = self._resolve(key)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(payload)

    def read_bytes(self, key: str) -> bytes:
        target = self._resolve(key)
        if not target.exists():
            raise FileNotFoundError(key)
        return target.read_bytes()

    def delete_many(self, keys: list[str]) -> None:
        for key in keys:
            target = self._resolve(key)
            if target.exists():
                target.unlink()

    def exists(self, key: str) -> bool:
        return self._resolve(key).exists()


class R2AudioStorage(AudioStorage):
    backend_name = "r2"

    def __init__(self) -> None:
        self.bucket_name = R2_BUCKET_NAME
        self.client = boto3.client(
            "s3",
            endpoint_url=R2_ENDPOINT,
            aws_access_key_id=R2_ACCESS_KEY_ID,
            aws_secret_access_key=R2_SECRET_ACCESS_KEY,
            region_name=R2_REGION,
            config=BotoConfig(signature_version="s3v4"),
        )

    def save_bytes(self, key: str, payload: bytes, content_type: str | None = None) -> None:
        extra: dict[str, str] = {}
        if content_type:
            extra["ContentType"] = content_type
        self.client.put_object(Bucket=self.bucket_name, Key=key, Body=payload, **extra)

    def read_bytes(self, key: str) -> bytes:
        response = self.client.get_object(Bucket=self.bucket_name, Key=key)
        return response["Body"].read()

    def delete_many(self, keys: list[str]) -> None:
        if not keys:
            return
        self.client.delete_objects(
            Bucket=self.bucket_name,
            Delete={"Objects": [{"Key": key} for key in keys], "Quiet": True},
        )

    def exists(self, key: str) -> bool:
        try:
            self.client.head_object(Bucket=self.bucket_name, Key=key)
        except Exception:
            return False
        return True


@lru_cache(maxsize=1)
def get_audio_storage() -> AudioStorage:
    if AUDIO_STORAGE_BACKEND == "r2":
        return R2AudioStorage()
    return LocalAudioStorage(AUDIO_STORAGE_LOCAL_DIR)


def guess_content_type(filename: str, fallback: str = "audio/webm") -> str:
    guessed, _ = mimetypes.guess_type(filename)
    return guessed or fallback

