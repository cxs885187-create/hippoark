from __future__ import annotations

import os
from functools import lru_cache
from pathlib import Path


BASE_DIR = Path(__file__).resolve().parent
ROOT_DIR = BASE_DIR.parent
IS_VERCEL = os.getenv("VERCEL", "").strip() == "1"
APP_ENV = os.getenv("APP_ENV", "production" if IS_VERCEL else "development").strip().lower() or "development"
IS_PRODUCTION = APP_ENV == "production"


@lru_cache(maxsize=1)
def _env_file_values() -> dict[str, str]:
    env_path = ROOT_DIR / ".env"
    if not env_path.exists():
        return {}

    values: dict[str, str] = {}
    for raw_line in env_path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        values[key.strip()] = value.strip().strip('"').strip("'")
    return values


def get_env(key: str, default: str = "") -> str:
    value = os.getenv(key, "").strip()
    if value:
        return value
    return _env_file_values().get(key, default)


def get_bool_env(key: str, default: bool) -> bool:
    raw = get_env(key, str(default)).strip().lower()
    return raw in {"1", "true", "yes", "on"}


def get_int_env(key: str, default: int) -> int:
    raw = get_env(key, str(default)).strip()
    try:
        return int(raw)
    except ValueError:
        return default


def parse_csv_env(key: str, default: list[str] | None = None) -> list[str]:
    raw = get_env(key, "")
    if not raw:
        return list(default or [])
    return [item.strip() for item in raw.split(",") if item.strip()]


def resolve_data_dir() -> Path:
    configured = get_env("DATA_DIR", "").strip()
    if configured:
        path = Path(configured)
    elif IS_VERCEL:
        path = Path("/tmp/hippoark")
    else:
        path = ROOT_DIR / "data"
    path.mkdir(parents=True, exist_ok=True)
    return path


def normalize_database_url(raw_url: str) -> str:
    if raw_url.startswith("postgres://"):
        return raw_url.replace("postgres://", "postgresql+psycopg://", 1)
    if raw_url.startswith("postgresql://") and "+psycopg" not in raw_url:
        return raw_url.replace("postgresql://", "postgresql+psycopg://", 1)
    return raw_url


DATA_DIR = resolve_data_dir()
DEFAULT_SQLITE_PATH = DATA_DIR / "hippoark_site.db"
DATABASE_URL = normalize_database_url(get_env("DATABASE_URL", f"sqlite:///{DEFAULT_SQLITE_PATH.as_posix()}"))
APP_SECRET = get_env("APP_SECRET", "hippoark-local-secret")

MODEL_PROVIDER_LABEL = get_env("MODEL_PROVIDER_LABEL", "SiliconFlow")
MODEL_API_KEY = get_env("MODEL_API_KEY", get_env("SILICONFLOW_API_KEY"))
MODEL_BASE_URL = get_env("MODEL_BASE_URL", get_env("SILICONFLOW_BASE_URL", "https://api.siliconflow.cn/v1"))
TRANSCRIPTION_MODEL_NAME = get_env("TRANSCRIPTION_MODEL_NAME", "FunAudioLLM/SenseVoiceSmall")
ASSET_MODEL_NAME = get_env("ASSET_MODEL_NAME", "deepseek-ai/DeepSeek-V3")

RESEARCHER_USERNAME = get_env("RESEARCHER_USERNAME", "researcher")
RESEARCHER_PASSWORD = get_env("RESEARCHER_PASSWORD", "hippoark2026")
COOKIE_NAME = get_env("COOKIE_NAME", "hippoark_research")
COOKIE_MAX_AGE = get_int_env("COOKIE_MAX_AGE", 60 * 60 * 24)
COOKIE_SECURE = get_bool_env("COOKIE_SECURE", IS_PRODUCTION or IS_VERCEL)
COOKIE_SAMESITE = get_env("COOKIE_SAMESITE", "lax").lower() or "lax"
COOKIE_DOMAIN = get_env("COOKIE_DOMAIN", "")

DEFAULT_CORS_ORIGINS = [
    "http://localhost:3000",
    "http://127.0.0.1:3000",
    "http://localhost:8501",
    "http://localhost:8502",
    "http://localhost:8503",
]

vercel_url = get_env("VERCEL_URL", "")
if vercel_url:
    DEFAULT_CORS_ORIGINS.append(f"https://{vercel_url}")

CORS_ORIGINS = parse_csv_env("CORS_ORIGINS", DEFAULT_CORS_ORIGINS)

AUDIO_STORAGE_LOCAL_DIR = Path(get_env("AUDIO_STORAGE_LOCAL_DIR", str(DATA_DIR / "audio"))).resolve()
AUDIO_STORAGE_LOCAL_DIR.mkdir(parents=True, exist_ok=True)

R2_ACCOUNT_ID = get_env("R2_ACCOUNT_ID")
R2_ACCESS_KEY_ID = get_env("R2_ACCESS_KEY_ID")
R2_SECRET_ACCESS_KEY = get_env("R2_SECRET_ACCESS_KEY")
R2_BUCKET_NAME = get_env("R2_BUCKET_NAME")
R2_REGION = get_env("R2_REGION", "auto")
R2_PUBLIC_BASE_URL = get_env("R2_PUBLIC_BASE_URL")
R2_ENDPOINT = get_env(
    "R2_ENDPOINT",
    f"https://{R2_ACCOUNT_ID}.r2.cloudflarestorage.com" if R2_ACCOUNT_ID else "",
)

R2_CONFIGURED = all([R2_ENDPOINT, R2_ACCESS_KEY_ID, R2_SECRET_ACCESS_KEY, R2_BUCKET_NAME])
AUDIO_STORAGE_BACKEND = get_env("AUDIO_STORAGE_BACKEND", "r2" if R2_CONFIGURED else "local").lower()

RECORDING_CHUNK_SECONDS = get_int_env("RECORDING_CHUNK_SECONDS", 20)
RECORDING_MAX_CHUNKS = get_int_env("RECORDING_MAX_CHUNKS", 64)

DEFAULT_SUBJECTS = [
    {"code": "P01", "display_name": "王奶奶"},
    {"code": "P02", "display_name": "李大爷"},
    {"code": "P03", "display_name": "陈阿婆"},
    {"code": "P04", "display_name": "张阿公"},
]
