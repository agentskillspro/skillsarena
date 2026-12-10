import re
import unicodedata


def slugify(text: str, max_len: int = 50) -> str:
    """Lowercase, ASCII-only, words joined by single hyphens, at most max_len chars,
    never ending in a hyphen."""
    text = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode()
    text = re.sub(r"[^a-zA-Z0-9]+", "-", text).strip("-").lower()
    return text[:max_len].rstrip("-")
