"""Mutable Python message dictionaries, backed by the native session store."""

from datetime import datetime
from pathlib import Path

from .. import _native


class ChatSession:
    def __init__(self, session_id=None):
        self._read(_native.session(session_id))

    def _read(self, data):
        data = dict(data)
        self.session_id = data.pop("session_id")
        self.messages = data.pop("messages")
        self.created_at = datetime.fromisoformat(data.pop("created_at"))
        self.updated_at = datetime.fromisoformat(data.pop("updated_at"))
        self.metadata = data.pop("metadata", {})
        self._extra = data

    def add_message(self, role, content, **kwargs):
        self.updated_at = datetime.now()
        self.messages.append(
            {
                "role": role,
                "content": content,
                "timestamp": self.updated_at.isoformat(),
                **kwargs,
            }
        )

    def get_messages(self):
        return [dict(role=m["role"], content=m["content"]) for m in self.messages]

    def to_dict(self):
        return dict(
            self._extra,
            session_id=self.session_id,
            messages=self.messages,
            created_at=self.created_at.isoformat(),
            updated_at=self.updated_at.isoformat(),
            metadata=self.metadata,
        )

    @classmethod
    def from_dict(cls, data):
        result = cls.__new__(cls)
        result._read(data)
        return result

    def export_markdown(self):
        return _native.markdown(self.to_dict())


class SessionManager:
    def __init__(self, base_dir=None):
        self.base_dir = Path(base_dir or Path.home() / ".ai_cli" / "sessions")
        self.base_dir.mkdir(parents=True, exist_ok=True)
        self._store = _native.Sessions(self.base_dir)

    def save(self, session):
        return Path(self._store.save(session.to_dict()))

    def load(self, session_id):
        data = self._store.load(session_id)
        return ChatSession.from_dict(data) if data else None

    def list_sessions(self, limit=None):
        return self._store.list(limit)

    def delete(self, session_id):
        return self._store.delete(session_id)

    def export_markdown(self, session_id):
        path = self._store.export(session_id)
        return Path(path) if path else None
