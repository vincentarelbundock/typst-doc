"""Private implementation."""


class Model:
    """A fitted model.

    Parameters
    ----------
    data : list
        The observations.
    """

    def predict(self, x):
        """Predict at new points.

        Parameters
        ----------
        x : list
            The new points.
        """

    def _cache(self):
        """Private even on a public class."""


def fit(data, weights=None):
    """Fit a model.

    Parameters
    ----------
    data : list
        The observations.
    weights : list, optional
        One weight per observation.
    """


def other(x):
    """Public-looking, but not exported: its module is private."""


def undocumented(x):
    return x
