//! The effects of a resolving spell or ability: [`Game::run`] does each in order, and each
//! kind of effect is done by a method in the file for its kind under `effects/`.
//!
//! Each method is handed the effect it does and reads its parts with `let ... else`, which
//! only the dispatch in `run_one` decides; an effect handed to the wrong method does
//! nothing.

use super::GONE;
use crate::choice::{Asked, Choice, Chooser};
use crate::eval::{Ctx, objects};
use crate::language::{Amount, Effect, Selector};
use crate::state::{Game, ObjectId, PlayerId, Target};

mod control;
mod counters;
mod hidden;
mod life;
mod permanents;
mod stack;
mod tokens;
mod turn;
mod zones;

impl Game {
    /// Do the effects of a resolving spell or ability, in order.
    pub fn run(&mut self, effects: &[Effect], ctx: &Ctx, chooser: &mut dyn Chooser) {
        for effect in effects {
            self.run_one(effect, ctx, chooser);
        }
    }

    fn run_one(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        match effect {
            Effect::Draw { .. } => self.draw_cards(effect, ctx, chooser),
            Effect::Destroy { .. } => self.destroy_chosen(effect, ctx, chooser),
            Effect::Exile { .. } => self.exile_chosen(effect, ctx, chooser),
            Effect::Return { .. } => self.return_chosen(effect, ctx, chooser),
            Effect::Sacrifice { .. } => self.sacrifice(effect, ctx, chooser),
            Effect::SacrificeThese { .. } => self.sacrifice_these(effect, ctx, chooser),
            Effect::Discard { .. } => self.discard_cards(effect, ctx, chooser),
            Effect::Mill { .. } => self.mill(effect, ctx, chooser),
            Effect::Scry { .. } | Effect::Surveil { .. } => self.scry(effect, ctx, chooser),
            Effect::Search { .. } => self.search(effect, ctx, chooser),
            Effect::Shuffle { .. } => self.shuffle(effect, ctx),
            Effect::Manifest { .. } => self.manifest(effect, ctx, chooser),
            Effect::Damage { .. } => self.damage(effect, ctx, chooser),
            Effect::Fight { .. } => self.fight(effect, ctx, chooser),
            Effect::GainLife { .. } => self.gain_life(effect, ctx, chooser),
            Effect::LoseLife { .. } => self.lose_life_each(effect, ctx),
            Effect::AddMana { .. } => self.add_mana(effect, ctx, chooser),
            Effect::Prevent { .. } => self.prevent(effect, ctx, chooser),
            Effect::Regenerate { .. } => self.regenerate(effect, ctx, chooser),
            Effect::Lose { .. } => self.lose_each(effect, ctx, chooser),
            Effect::PutCounters { .. } => self.put_counters_each(effect, ctx, chooser),
            Effect::RemoveCounters { .. } => self.remove_counters(effect, ctx, chooser),
            Effect::Proliferate {} => self.proliferate(ctx, chooser),
            Effect::Level { .. } => self.level(effect, ctx),
            Effect::CreateTokens { .. } => self.create_tokens(effect, ctx, chooser),
            Effect::CopyTokens { .. } => self.copy_tokens(effect, ctx, chooser),
            Effect::Emblem { .. } => self.emblem(effect, ctx),
            Effect::Continuous { .. } => self.continuous(effect, ctx, chooser),
            Effect::Tap { .. } | Effect::Untap { .. } => self.tap_chosen(effect, ctx, chooser),
            Effect::Attach { .. } => self.attach_chosen(effect, ctx, chooser),
            Effect::Transform { .. } | Effect::FlipCard { .. } => {
                self.turn_over(effect, ctx, chooser);
            }
            Effect::Goad { .. } => self.goad(effect, ctx, chooser),
            Effect::Designate { name, who } => {
                if let Some(player) = self.players_of(ctx, who).first().copied() {
                    self.designate(name, player);
                }
            }
            Effect::Meld { with } => self.meld(ctx, with, chooser),
            Effect::Venture { dungeons } => self.venture(ctx.controller, dungeons, chooser),
            Effect::Intimidate { who } => self.intimidate_each(who, ctx, chooser),
            Effect::Pitch { count } => self.pitch_cards(count, ctx, chooser),
            Effect::Cast { .. } | Effect::CastFree { .. } => self.cast_chosen(effect, ctx, chooser),
            Effect::Cascade { .. } => self.cascade(effect, ctx, chooser),
            Effect::Counter { .. } => self.counter(effect, ctx, chooser),
            Effect::CopySpell { .. } => self.copy_spell(effect, ctx, chooser),
            // The game's rules take an attack off the stack; resolved, it does nothing.
            Effect::Attack {} => {}
            Effect::If { .. } => self.run_if(effect, ctx, chooser),
            Effect::ForEach { .. } => self.for_each(effect, ctx, chooser),
            Effect::May { .. } => self.may(effect, ctx, chooser),
            Effect::Unless { .. } => self.unless(effect, ctx, chooser),
            Effect::Flip { .. } => self.flip(effect, ctx, chooser),
            Effect::Delayed { .. } => self.delay(effect, ctx),
            Effect::Replacing { .. } => self.replacing(effect, ctx, chooser),
            Effect::Reveal { .. } => self.reveal_chosen(effect, ctx, chooser),
            Effect::Look { .. } => self.look_at(effect, ctx, chooser),
            Effect::Clash { .. } => self.clash(effect, ctx, chooser),
            Effect::NameCard {} => self.name_card(ctx, chooser),
            Effect::Vote { .. } => self.vote(effect, ctx, chooser),
            Effect::OneOf { .. } => self.one_of(effect, ctx, chooser),
            Effect::Exchange { .. } => self.exchange(effect, ctx, chooser),
            Effect::EndTurn {} => self.end_turn(chooser),
            Effect::ControlTurn { who } => {
                for player in self.players_of(ctx, who) {
                    self.control_next_turn(player, ctx.controller);
                }
            }
            Effect::Restart { .. } => self.restart_game(effect, ctx),
            Effect::Epic {} => self.epic(ctx),
            Effect::Daytime { day } => self.extra_mut().set_day(*day),
            Effect::PhaseOut { .. } => self.phase_out_chosen(effect, ctx, chooser),
            Effect::MustBlock { .. } => self.must_block(effect, ctx, chooser),
            Effect::Mark { .. } => self.mark(effect, ctx, chooser),
            Effect::Haunt { .. } => self.haunt(effect, ctx, chooser),
        }
    }

    /// The players and objects a selector picks out for an effect, the controller, or the
    /// player the selector names, choosing where the selector says to choose one.
    pub(super) fn pick(
        &self,
        ctx: &Ctx,
        selector: &Selector,
        chooser: &mut dyn Chooser,
    ) -> Vec<Target> {
        let look = self.look();
        let found = look.select(ctx, selector);
        let player = match selector {
            Selector::Choose(_) => Some(ctx.controller),
            Selector::ChosenBy { who, .. } => look.player(ctx, who),
            _ => return found.into_iter().filter(|target| *target != GONE).collect(),
        };
        let Some(player) = player else {
            return Vec::new();
        };
        let options = objects(found).into_iter().map(Choice::Object);
        match self.ask(chooser, player, Asked::Choose, options.collect()) {
            Some(Choice::Object(id)) => vec![Target::Object(id)],
            _ => Vec::new(),
        }
    }

    /// The objects a selector picks out for an effect.
    fn chosen(&self, ctx: &Ctx, selector: &Selector, chooser: &mut dyn Chooser) -> Vec<ObjectId> {
        objects(self.pick(ctx, selector, chooser))
    }

    /// The players a selector picks out for an effect.
    fn players_of(&self, ctx: &Ctx, selector: &Selector) -> Vec<PlayerId> {
        let found = self.look().select(ctx, selector).into_iter();
        found.filter_map(Target::player).collect()
    }

    /// An amount as a count, none below nothing.
    fn number(&self, ctx: &Ctx, amount: &Amount) -> u32 {
        u32::try_from(self.look().amount(ctx, amount)).unwrap_or(0)
    }

    /// The top cards of a player's library, the top one first.
    fn top(&self, player: PlayerId, count: u32) -> Vec<ObjectId> {
        let library = self.player(player).library.iter().rev();
        library.take(count as usize).copied().collect()
    }
}
