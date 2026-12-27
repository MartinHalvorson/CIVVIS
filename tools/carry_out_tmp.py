"""TEMPORARY, never merged. A recorded game shows what another player's orders did. Between two looks of one turn
this puts the rival's own orders into the next state, as Civilization VI does: builds, research, civic, government, cards."""
import json

DONE = {"unit", "produce", "produce_next", "research", "civic", "government", "policy_deck", "combat_policy", "order_verified",
        "order_failed", "order_unverified", "preview", "turn_verified", "city_focus"}


class Carried:
    def __init__(self) -> None:
        self.turn = None
        self.orders: list[dict] = []
        self.look = 0
        # What lasts beyond the turn, once the rival has ordered it: its government and its cards.
        self.kept: dict = {}

    def state(self, event: dict) -> dict:
        """The state of the next look, with the orders of this turn's looks so far carried out."""
        event.update(self.kept)
        if event["turn"] != self.turn:
            self.turn, self.orders, self.look = event["turn"], [], 1
            self.queues = {city["id"]: city.get("producing") for city in event.get("cities") or []}
            return event
        self.look += 1
        builds, sites = dict(self.queues), {}
        for order in self.orders:
            kind, verb = order["kind"], order.get("verb")
            if kind == "produce":
                builds[int(order["subject"])] = verb
                sites[int(order["subject"])] = (order.get("x"), order.get("y"))
            elif kind in ("research", "civic"):
                event[kind] = verb
        for city in event.get("cities") or []:
            name = builds.get(city["id"])
            if not name or name == city.get("producing"):
                continue
            row = next((row for row in city.get("buildable") or [] if row.get("t") == name), {})
            city["producing"] = name
            city["production_turns"] = max(row.get("p") or 0, 2)
            city["production_cost"], city["production_progress"] = row.get("c", 60), row.get("pr", 0)
            # A begun district stands on its plot from the moment it is ordered.
            x, y = sites.get(city["id"], (None, None))
            placed = city.setdefault("districts", [])
            if name.startswith("DISTRICT_") and x is not None and not any((d["x"], d["y"]) == (x, y) for d in placed):
                placed.append({"type": name, "x": x, "y": y, "complete": False, "pillaged": False, "damage": 0,
                               "max_damage": 0, "wall_damage": 0, "max_wall_damage": 0})
        return event

    def answered(self, orders: list[dict]) -> None:
        self.orders += orders
        for order in orders:
            if order["kind"] == "government":
                self.kept["government"] = order["verb"]
            elif order["kind"] == "policy_deck":
                self.kept["policies"] = [card for card in order["verb"].split(",") if card]

    def plain(self) -> bool:
        """Whether everything ordered so far this turn is something this carries out."""
        return all(order["kind"] in DONE for order in self.orders)
