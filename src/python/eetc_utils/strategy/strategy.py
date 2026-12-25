"""Abstract base class for trading strategies."""

from abc import ABC, abstractmethod

import pandas as pd


class Strategy(ABC):
    """Base class for strategies.

    This class provides a simple interface/framework for how a strategy is built.
    """

    def __init__(self, name="strategy"):
        self.name = name

    @abstractmethod
    def on_start(self):
        """Prepare the strategy before data arrives.

        Data fetching, pre-processing, pre-market calculations, model
        training/initialization etc.
        """
        pass

    @abstractmethod
    def on_data(self, data: dict | pd.DataFrame):
        """Handle incoming data.

        Evaluate it, execute trades, manage positions, etc.

        :param data: Input data (bar, tick, other.)
        """
        pass

    @abstractmethod
    def on_stop(self):
        """Shut the strategy down.

        Clean up connections, close positions, post-process, save data, etc.
        """
        pass

    @abstractmethod
    def run(self):
        """Call on_start(), on_data() and on_stop() plus any other "glue" logic.

        Example:
            try:
                self.on_start()
                for data in data_stream:  # glue logic
                    should_trade = self.on_data(data)
                    if should_trade:
                        execute_trade()
            except Exception:
                raise
            finally:
                self.on_stop()
        """
        pass
