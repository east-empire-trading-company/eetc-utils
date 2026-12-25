from typing import Any


class Strategy:
    """Base class for strategies."""

    def __init__(self, name="strategy"):
        self.name = name

    def on_start(self, context: dict[str, Any]):
        pass

    def on_data(self, data: dict[str, Any], timestamp, context: dict[str, Any]):
        raise NotImplementedError

    def on_stop(self, context: dict[str, Any]):
        pass
