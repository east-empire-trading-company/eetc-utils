"""Base class for strategies run by the backtesting engines."""

from typing import Any


class Strategy:
    """Base class for strategies."""

    def __init__(self, name="strategy"):
        self.name = name

    def on_start(self, context: dict[str, Any]):
        """Prepare the strategy before the first bar."""

    def on_data(self, data: dict[str, Any], timestamp, context: dict[str, Any]):
        """Handle one bar; place orders through `context["place_order"]`."""
        raise NotImplementedError

    def on_stop(self, context: dict[str, Any]):
        """Clean up after the last bar."""
