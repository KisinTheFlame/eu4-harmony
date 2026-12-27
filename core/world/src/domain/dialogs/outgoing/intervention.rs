//! Read the war from the recipient's side, including separate peace checks.
//! The recipient need not lead that side.
use super::*;
use eu4_harmony_core_native::objects::War;

const GOAL_NAME: usize = 0x40;
const GOAL_DESC: usize = 0x48;
const GOAL_PROGRESS: usize = 0xa0;
static SCORE_TEXT: CheckedCall<3> = CheckedCall::direct(0xf17c3f, "e8 8c 69 5a 00", "intervention war score");
static FULL_ALLY: CheckedCall<3> = CheckedCall::direct(0xf17f56, "e8 95 15 e7 ff", "full ally in the selected war");
static GLOW_RULE: CheckedCall<0> = CheckedCall::direct(0xf17fb7, "e8 24 16 21 ff", "intervention shield glow rule");

pub(super) fn points() -> Vec<Point> {
    vec![
        SCORE_TEXT.point(),
        FULL_ALLY.point(),
        GLOW_RULE.point(),
        Point::keep(0xf1ea83, "8b 82 98 22 00 00 39 81 98 22 00 00", "order intervention participants by rating").uses(&[Country::RATING]),
        Point::keep(0xf17b44, "ff 50 40", "selected war goal name").uses(&[GOAL_NAME]),
        Point::keep(0xf17b72, "48 8b 08 4c 8b 91 a0 00 00 00", "selected war goal progress").uses(&[GOAL_PROGRESS]),
        Point::keep(0xf19336, "ff 90 a0 00 00 00 48 8b 03 48 8d 55 d0 48 8b cb ff 50 48", "selected war goal hover description")
            .uses(&[GOAL_PROGRESS, GOAL_DESC]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Participant {
    pub tag: Tag,
    pub name: GameText,
    pub shield_delayed: GameText,
    pub leader_tip: GameText,
    pub not_full_ally_tip: GameText,
    pub no_peace_tip: GameText,
    pub great_power: bool,
    pub leader: bool,
    pub no_full_ally: bool,
    pub no_peace: bool,
}

impl Participant {
    fn extra_bytes(&self) -> usize {
        len(&self.name) + len(&self.shield_delayed) + len(&self.leader_tip) + len(&self.not_full_ally_tip) + len(&self.no_peace_tip)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Intervention {
    pub name: GameText,
    pub score: GameText,
    pub goal: GameText,
    pub goal_delayed: GameText,
    pub progress: Option<i32>,
    pub allies: Box<[Participant]>,
    pub enemies: Box<[Participant]>,
}

impl Intervention {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + len(&self.name)
            + len(&self.score)
            + len(&self.goal)
            + len(&self.goal_delayed)
            + size_of_val(self.allies.as_ref())
            + size_of_val(self.enemies.as_ref())
            + self.allies.iter().chain(self.enemies.iter()).map(Participant::extra_bytes).sum::<usize>()
    }
}

fn side(m: &Memory, world: &World, war: War, tags: &[Tag], opposing: bool, glow: bool) -> GResult<Box<[Participant]>> {
    let mut rows = Vec::with_capacity(tags.len());
    for (index, &tag) in tags.iter().enumerate() {
        let c = crate::country(m, world, tag)?;
        let leader = index == 0;
        let great_power = glow && crate::domain::bar::GLOW_TAG.target().call(m, [tag.0 as usize])? as u8 != 0 && m.u8(c.addr() + Country::SHIELD_GLOW)? != 0;
        let no_full_ally = !leader && FULL_ALLY.target().call(m, [war.addr(), tag.0 as usize, 0])? as u8 == 0;
        let no_peace = opposing && !leader && !peace::separate(m, world, tag)?;
        let rating = c.rating(m)?;
        let name = country_name(m, world, tag)?;
        let shield_delayed = if great_power {
            text(game_string::localized_with(m, c"WHO_IS_GREAT_POWER".as_ptr() as usize, &[(c"WHO", name.as_bytes())])?)?
        } else {
            GameText::empty()
        };
        let leader_tip = if leader {
            text(game_string::localized_with(m, c"WAR_OVERVIEW_IS_LEADER_DESC".as_ptr() as usize, &[(c"WHO", name.as_bytes())])?)?
        } else {
            GameText::empty()
        };
        let not_full_ally_tip = if no_full_ally {
            text(game_string::localized_with(m, c"WAR_OVERVIEW_NOT_FULL_ALLY".as_ptr() as usize, &[(c"COUNTRY", name.as_bytes())])?)?
        } else {
            GameText::empty()
        };
        let no_peace_tip = if no_peace {
            text(game_string::localized_with(m, c"WAR_OVERVIEW_NO_PEACE".as_ptr() as usize, &[(c"COUNTRY", name.as_bytes())])?)?
        } else {
            GameText::empty()
        };
        rows.push((
            rating,
            Participant { tag, name, shield_delayed, leader_tip, not_full_ally_tip, no_peace_tip, leader, great_power, no_full_ally, no_peace },
        ));
    }
    Ok(ordered_side(rows))
}

fn ordered_side(mut rows: Vec<(i32, Participant)>) -> Box<[Participant]> {
    // 0xf176c0 invokes 0xf1e980 (and its enemy wrapper 0xf1b970) on both sides,
    // keeping the war leader at index 0 and sorting the rest by descending rating.
    if rows.len() > 1 {
        rows[1..].sort_by_key(|(rating, _)| std::cmp::Reverse(*rating));
    }
    rows.into_iter().map(|(_, row)| row).collect()
}

pub(super) fn capture(m: &Memory, world: &World, recipient: Tag, opponent: Tag) -> GResult<Intervention> {
    let selected = war::negotiation(m, world, recipient, opponent)?;
    let leader = selected.allies[0];
    let war = selected.war;
    let score =
        if leader == recipient { selected.score } else { war::SCORE.target().call(m, [war.addr(), leader.0 as usize, opponent.0 as usize, 0, 0])? as i32 };
    let score = text(game_string::written(m, |out| SCORE_TEXT.target().call(m, [out, score as usize, 1]))?.1)?;
    let (goal, goal_delayed, progress) = if let Some(at) = war::goal_info(m, war)?.active {
        let name = game_string::written(m, |out| m.call(m.vslot(at, GOAL_NAME)?, &[at, out]))?.1;
        let mut raw = 0i32;
        m.call(m.vslot(at, GOAL_PROGRESS)?, &[at, std::ptr::from_mut(&mut raw) as usize, leader.0 as usize, 0])?;
        // 0xf19336 calls +0xa0 into the delayed string and immediately overwrites
        // it with "\n" + +0x48 via 0x94f30, which 0xb7caf0 then trims via 0x17043c0.
        let desc = game_string::written(m, |out| m.call(m.vslot(at, GOAL_DESC)?, &[at, out]))?.1;
        (text(name)?, text(desc)?, Some(raw.wrapping_mul(100) / 1000))
    } else {
        (text(game_string::unformatted(m, "nowargoal")?)?, GameText::empty(), None)
    };
    let glow = GLOW_RULE.target().call(m, [])? as u8 != 0;
    let recipient_world = World { player: crate::player::Player::Plays(recipient), ..*world };
    Ok(Intervention {
        name: selected.name,
        score,
        goal,
        goal_delayed,
        progress,
        allies: side(m, &recipient_world, war, &selected.allies, false, glow)?,
        enemies: side(m, &recipient_world, war, &selected.opponents, true, glow)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_leader_stays_first_and_both_sides_sort_by_rating() {
        let member = |tag, rating| {
            (
                rating,
                Participant {
                    tag: Tag(tag),
                    name: GameText::from_bytes("AB").unwrap(),
                    shield_delayed: GameText::empty(),
                    leader_tip: GameText::empty(),
                    not_full_ally_tip: GameText::empty(),
                    no_peace_tip: GameText::empty(),
                    leader: tag == 1,
                    great_power: false,
                    no_full_ally: false,
                    no_peace: false,
                },
            )
        };
        let rows = vec![member(1, 1), member(2, 4), member(3, 10), member(4, 10)];
        let war =
            Intervention { name: GameText::from_bytes("W").unwrap(), allies: ordered_side(rows.clone()), enemies: ordered_side(rows), ..Default::default() };
        let tags = |side: &[Participant]| side.iter().map(|p| p.tag.0).collect::<Vec<_>>();
        assert_eq!(tags(&war.allies), [1, 3, 4, 2]);
        assert_eq!(tags(&war.enemies), [1, 3, 4, 2]);
        let v = Verdict { intervention: Some(Box::new(war)), ..Verdict::default() };
        assert_eq!(v.variable_bytes(), size_of::<Intervention>() + 8 * size_of::<Participant>() + 17);
    }
}
