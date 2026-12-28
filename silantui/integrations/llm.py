"""Callable model commands backed by the Rust client."""

from .. import _native


class LLM:
    """Load one connection and system instruction. Each call has its own prompt."""

    def __init__(
        self,
        profile=None,
        *,
        model=None,
        system=None,
        user=None,
        base_url=None,
        token=None,
        provider=None,
    ):
        self._client = _native.Model(
            profile,
            model=model,
            system=system,
            user=user,
            base_url=base_url,
            token=token,
            provider=provider,
        )

    configure = staticmethod(_native.Model.configure)

    @classmethod
    def load(cls, profile=None, **options):
        """Resolve a saved command or the default connection."""
        return cls(profile, **options)

    model = property(lambda self: self._client.model)
    user = property(lambda self: self._client.user)
    base_url = property(lambda self: self._client.base_url)

    def _request(self, model):
        return self._client if model is None else self._client.with_model(model)

    def submit(self, prompt, *, model=None):
        """Return the complete answer. A model override applies to this call only."""
        return self._request(model).submit(prompt)

    __call__ = submit

    def stream(self, prompt, *, model=None):
        """Return an iterator of answer fragments."""
        return self._request(model).stream(prompt)
