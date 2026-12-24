"""Python iterator interface to the native HTTP client."""

import json
from .. import _native

PRESET_CONFIGS = json.loads(_native.PRESETS)


def get_preset_config(preset):
    if preset not in PRESET_CONFIGS:
        raise ValueError(
            f"Unknown preset: {preset}. Available: {', '.join(PRESET_CONFIGS)}"
        )
    return PRESET_CONFIGS[preset].copy()


class AIClient:
    def __init__(
        self,
        api_key=None,
        base_url=None,
        model="gpt-3.5-turbo",
        max_tokens=4096,
        timeout=60.0,
        *,
        provider="openai",
    ):
        self.client = _native.Client(
            api_key or "dummy-key",
            base_url,
            model,
            max_tokens,
            timeout,
            provider == "anthropic",
        )

    model = property(
        lambda self: self.client.model,
        lambda self, value: setattr(self.client, "model", value),
    )
    max_tokens = property(
        lambda self: self.client.max_tokens,
        lambda self, value: setattr(self.client, "max_tokens", value),
    )

    @staticmethod
    def _messages(message, history):
        return [*(history or []), {"role": "user", "content": message}]

    def chat(self, message, system=None, conversation_history=None, temperature=0.7):
        return self.client.chat(
            self._messages(message, conversation_history), system, temperature
        )

    def chat_stream(
        self, message, system=None, conversation_history=None, temperature=0.7
    ):
        yield from self.client.stream(
            self._messages(message, conversation_history), system, temperature
        )

    @classmethod
    def from_config(cls, config):
        fields = ("api_key", "base_url", "model", "max_tokens", "timeout", "provider")
        return cls(**{k: config[k] for k in fields if k in config})


__all__ = ["AIClient", "PRESET_CONFIGS", "get_preset_config"]
