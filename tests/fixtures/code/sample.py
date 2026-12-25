"""Module docs."""
import os
from typing import Any

MAX_RETRIES: int = 3
lookup = {"a": 1}

if os.name == "nt":
    def platform() -> str:
        return "windows"
else:
    def platform() -> str:
        return "unix"


@decorated(option=1)
class Client(Base, metaclass=Meta):
    timeout: float = 1.0
    retries = 2

    def __init__(self, url: str, *, verify: bool = True) -> None:
        self.url = url

    @property
    def name(self) -> str:
        def helper():
            pass
        return "x"

    async def fetch(
        self,
        path: str,
        params: dict[str, Any] | None = None,
    ) -> bytes:
        ...

    class Config:
        strict = True


def main():
    print("hi")
