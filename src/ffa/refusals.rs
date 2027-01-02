//! Optional stress tests. Trade can settle immediately without a reply
//! from the other seat, so model a refusal before either side transfers
//! anything. Both arms and every seat face the same reception.
use civvis::game::{Action, ActionGate, DealItems, Game};
use std::any::Any;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Luxuries,
    Pacts,
    Both,
}

impl Refusal {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "luxuries" => Ok(Self::Luxuries),
            "pacts" => Ok(Self::Pacts),
            "both" => Ok(Self::Both),
            _ => Err("expected luxuries, pacts or both".into()),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Luxuries => "luxuries",
            Self::Pacts => "pacts",
            Self::Both => "both",
        }
    }
}

pub(super) fn has_luxury(g: &Game, terms: &DealItems) -> bool {
    terms.resources.iter().any(|(id, &count)| {
        count > 0
            && g.rules
                .resources
                .get(id)
                .is_some_and(|r| r.class == "luxury")
    })
}

impl ActionGate for Refusal {
    fn refuses(&mut self, g: &mut Game, _: usize, action: &Action) -> Option<&'static str> {
        match action {
            Action::Trade { offer, request, .. } | Action::PeaceTerms { offer, request, .. }
                if !matches!(self, Self::Pacts)
                    && (has_luxury(g, offer) || has_luxury(g, request)) =>
            {
                Some("the other player declined a luxury deal")
            }
            Action::ProposeDeal {
                friendship,
                alliance,
                ..
            } if !matches!(self, Self::Luxuries) && (*friendship || alliance.is_some()) => {
                Some("the other player declined a pact")
            }
            _ => None,
        }
    }
    fn clone_box(&self) -> Box<dyn ActionGate> {
        Box::new(*self)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}
