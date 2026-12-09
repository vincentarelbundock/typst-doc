"""A package that keeps its implementation in private modules."""

from ._impl import Model, fit as estimate, undocumented
from .public import shared
from .sub import nested

__all__ = ["Model", "estimate", "shared", "nested", "undocumented", "VERSION"]

VERSION = "1.0"
