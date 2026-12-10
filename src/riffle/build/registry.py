"""Which game declares which capability, and which models a build runs for it.

A game's curation file declares what the game is made of and what Riffle does for it.
The build does five of those things, each with models of its own under the game's folder
in the project: ``identity`` (what an item is and what seeds its id), ``parts`` (faces,
pitch values, profiles), ``variants`` (what makes two products distinct), ``boosters``
(what a pack can hold), and ``rules`` (the publisher's rules documents and the editions
they date). The registry picks a game's models by their tags, leaves out the models of a
capability the game does not declare, and refuses by name anything asked of one.

A shared table holds the rows of every game that gives it some. A game gives a table
rows with a model named ``<game>__<table>``, so adding a game adds models and changes no
table.
"""

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

import riffle.curation as curation
from riffle.build.project import Model
from riffle.common.errors import RiffleError
from riffle.curation import Game

BUILT = ("identity", "parts", "variants", "boosters", "rules")
"""The capabilities the build has models for; the others run where lists are read."""


class Undeclared(RiffleError):
    """Something was asked of a game that its curation file does not declare."""


@dataclass(frozen=True)
class Selection:
    """The models a build runs: who fills each shared table, and what is left out."""

    providers: Mapping[str, tuple[str, ...]]
    """Each shared table, with the games that give it rows."""
    left_out: tuple[str, ...]
    """The models of capabilities their games do not declare."""


@dataclass(frozen=True)
class Registry:
    """The games, as their curation files declare them."""

    games: Mapping[str, Game]

    def game(self, code: str) -> Game:
        """Return a game.

        Raises:
            Undeclared: No curation file declares the game.
        """
        if code not in self.games:
            raise Undeclared(f"no curation file declares the game {code}")
        return self.games[code]

    def require(self, code: str, capability: str) -> Game:
        """Return a game that declares a capability.

        Raises:
            Undeclared: The game does not declare it, or is not declared itself.
        """
        game = self.game(code)
        if capability not in game.capabilities:
            raise Undeclared(
                f"{game.name} ({code}) does not declare the capability {capability}"
            )
        return game

    def models(
        self, code: str, capability: str, models: Sequence[Model]
    ) -> tuple[Model, ...]:
        """Return a game's models for one capability.

        Raises:
            Undeclared: The game does not declare the capability.
        """
        self.require(code, capability)
        return tuple(
            model
            for model in models
            if (model.game, model.capability) == (code, capability)
        )

    def selected(self, models: Sequence[Model]) -> Selection:
        """Choose the models a build runs from those the project holds.

        Raises:
            Undeclared: A model belongs to a game no curation file declares, or to no
                capability the build has.
        """
        providers: dict[str, list[str]] = {}
        left_out = []
        for model in models:
            if model.game:
                game = self.game(model.game)
                if model.capability not in BUILT:
                    raise Undeclared(
                        f"the model {model.name} is tagged for the capability "
                        f"{model.capability or 'none'}, and the build has "
                        f"{', '.join(BUILT)}"
                    )
                if model.capability not in game.capabilities:
                    left_out.append(model.name)
                elif model.name.startswith(f"{model.game}__"):
                    providers.setdefault(
                        model.name.removeprefix(f"{model.game}__"), []
                    ).append(model.game)
        return Selection(
            {table: tuple(sorted(games)) for table, games in providers.items()},
            tuple(left_out),
        )


def read(root: Path | None = None) -> Registry:
    """Read the registry from a curation folder; the checkout's when none is given."""
    return Registry(curation.games(root))
