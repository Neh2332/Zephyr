use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use serde_json::Value;

use crate::fault::{Res, refused, wrong};
use crate::marks::{Element, Spot, distance, in_order};
use crate::monitors::Rect;
use crate::os::{Button, Mouse, Target, Window};
use crate::puzzles;
use crate::py::{cut, title};
use crate::reflex::{self, AnyCue, Board, Sign, SpotCue};
use crate::rx;
use crate::shield;
use crate::steps::{Step, landing, normal_combo, parse_keys, risk_of_click, risk_of_keys};

use super::*;

type Shown = HashSet<(String, Rect)>;
type Strokes = crate::pictures::Lines;

fn nap(millis: u64) {
    std::thread::sleep(Duration::from_millis(millis));
}

fn whole(points: (f64, f64)) -> Spot {
    (points.0.round_ties_even() as i32, points.1.round_ties_even() as i32)
}

fn many(action: &Step, usual: u64) -> u64 {
    action.get("count").and_then(Value::as_u64).filter(|count| *count > 0).unwrap_or(usual)
}

fn placed<'e>(found: impl Iterator<Item = &'e Element>) -> Shown {
    found.map(|one| (one.name.clone(), one.rect)).collect()
}

impl Pc {
    pub fn board_rect(&mut self, window: Window) -> Res<Rect> {
        let area = self.within_screen(window);
        if area.2 - area.0 < 8 || area.3 - area.1 < 8 { wrong("That window isn't on the screen") } else { Ok(area) }
    }

    fn part_of(&self, area: Rect, part: Rect) -> Res<crate::frame::Frame> {
        self.grab((area.0 + part.0, area.1 + part.1, area.0 + part.2, area.1 + part.3))
    }

    pub fn do_echo(&mut self, action: &Step) -> Res<()> {
        if super::mouse::has_spot(action) {
            self.do_click(action)?;
        }
        let owner = self.guard()?;
        if self.front() != owner && !self.in_use() {
            self.os.raise(owner);
        }
        let area = self.board_rect(owner)?;
        let (began, mut rounds, mut board, mut last) = (clock(), 0, None, None);
        while clock() - began < 1800.0 && rounds < many(action, 1000) {
            let order;
            (board, order) = self.watch_tiles(area, board, last)?;
            let Some(tiles) = board.as_ref().filter(|_| !order.is_empty()).map(|board| board.tiles.clone()) else { break };
            self.act(format!("Repeating {}", order.len()));
            for number in &order {
                let (x, y, size) = tiles[*number];
                self.click_fast((area.0 + x + size / 2, area.1 + y + size / 2), owner, 0.05, "Another window is in front of the game")?;
                self.pause(0.14)?;
            }
            rounds += 1;
            last = order.last().copied();
            self.act("Watching the pattern");
        }
        if rounds == 0 { wrong("No tiles lit up") } else { Ok(()) }
    }

    fn click_fast(&mut self, spot: Spot, owner: Window, seconds: f64, trouble: &str) -> Res<()> {
        let (target, top) = self.window_at(spot)?;
        if top != owner {
            return wrong(trouble);
        }
        self.jump(spot, seconds);
        self.post_click(target, spot, Button::Left, 1)
    }

    fn watch_tiles(&self, area: Rect, mut board: Option<Board>, mut last: Option<usize>) -> Res<(Option<Board>, Vec<usize>)> {
        let all = (0, 0, area.2 - area.0, area.3 - area.1);
        let (mut order, mut on, mut dark, mut other): (Vec<usize>, HashSet<usize>, i32, usize) = Default::default();
        let began = clock();
        let (mut changed, mut looked, mut there) = (began, began, began);
        if let Some(board) = board.as_mut().filter(|_| last.is_some()) {
            on = board.lit(&self.part_of(area, board.area())?);
        }
        loop {
            let now = clock();
            if now - began >= 180.0 {
                break;
            }
            self.check()?;
            if board.is_none() || now - looked > 0.15 {
                let found = Board::new(&self.part_of(area, all)?);
                looked = now;
                if !found.tiles.is_empty() {
                    there = now;
                }
                if order.is_empty() && (board.is_some() && now - there > 2.0 || now - began > 6.0) {
                    break;
                }
                if found.tiles.is_empty() && order.is_empty() {
                    self.pause(0.02)?;
                    continue;
                }
                let before = std::mem::replace(&mut other, found.tiles.len());
                match &mut board {
                    Some(board) if other == board.tiles.len() => board.tiles = found.tiles,
                    _ if other > 0 && (order.is_empty() || other == before) => {
                        board = Some(found);
                        on.clear();
                        order.clear();
                    }
                    _ => {}
                }
            }
            let Some(held) = &mut board else { continue };
            let lit = held.lit(&self.part_of(area, held.area())?);
            let was = std::mem::replace(&mut on, lit);
            if last.is_some_and(|last| !on.contains(&last)) && now - began > 0.3 {
                last = None;
            }
            let mut fresh: Vec<usize> = on.iter().copied().filter(|one| !was.contains(one) && Some(*one) != last).collect();
            fresh.sort_unstable();
            order.extend(fresh);
            if on.iter().any(|one| Some(*one) != last) {
                (changed, dark) = (now, 0);
            } else {
                dark += 1;
            }
            if !order.is_empty() && dark > 8 && now - changed > 0.7 {
                held.follow(&self.part_of(area, all)?);
                break;
            }
            nap(2);
        }
        Ok((board, order))
    }

    pub fn do_chase(&mut self, action: &Step) -> Res<()> {
        let aimed = self.target(action)?;
        let first = aimed.spot;
        if self.covered(first) {
            self.os.raise(self.window);
            self.pause(0.2)?;
        }
        let owner = self.window_at(first)?.1;
        let risky = risk_of_click(&aimed.name, &self.exe(owner), "", false);
        let why = self.shield.click(&aimed.name, "button", risky);
        self.refuse(why)?;
        if risky {
            self.approve(&format!("Click \"{}\" again and again in {}", cut(&aimed.name, 80), cut(&self.os.title(owner), 60)), "")?;
        }
        let area = self.board_rect(owner)?;
        let began = clock();
        let (mut seen, mut hits, mut stuck, mut clicked, mut clicked_at) = (began, 0, 0, None::<Spot>, 0.0);
        let wanted = reflex::learn(&self.grab(area)?, (first.0 - area.0, first.1 - area.1))?;
        let near = wanted.size.0.max(wanted.size.1) as f64 / 3.0;
        while hits < many(action, 1000) {
            self.check()?;
            let now = clock();
            if now - seen > 2.5 || now - began > 90.0 || clicked.is_some_and(|spot| self.front() != owner && self.covered(spot)) {
                break;
            }
            let spots = reflex::find(&self.grab(area)?, &wanted).into_iter().map(|(x, y)| (x + area.0, y + area.1));
            let fresh = spots.filter(|spot| clicked.is_none_or(|clicked| now - clicked_at > 0.3 || distance(*spot, clicked) > near));
            let Some(spot) = fresh.min_by(|one, other| distance(*one, clicked.unwrap_or(first)).total_cmp(&distance(*other, clicked.unwrap_or(first)))) else {
                nap(1);
                continue;
            };
            let (target, top) = self.window_at(spot)?;
            stuck = if clicked.is_some_and(|clicked| distance(spot, clicked) < 4.0) { stuck + 1 } else { 0 };
            if stuck == 5 {
                return wrong("The target stays there when I click it");
            }
            if top != owner {
                break;
            }
            self.post_click(target, spot, Button::Left, 1)?;
            self.jump(spot, 0.04);
            hits += 1;
            (clicked, clicked_at) = (Some(spot), clock());
            seen = clicked_at;
        }
        if hits == 0 { wrong("No target like that is showing") } else { Ok(()) }
    }

    fn watched_box(&mut self, action: &Step, spot: Spot, edge: Rect) -> Res<Rect> {
        let around = match id_of(action) {
            Some(id) => self.element(id)?.rect,
            None => (spot.0 - 30, spot.1 - 30, spot.0 + 30, spot.1 + 30),
        };
        let area = (around.0.max(spot.0 - 60).max(edge.0), around.1.max(spot.1 - 60).max(edge.1), around.2.min(spot.0 + 60).min(edge.2), around.3.min(spot.1 + 60).min(edge.3));
        if area.2 - area.0 < 3 || area.3 - area.1 < 3 { wrong("That spot isn't on the screen") } else { Ok(area) }
    }

    pub fn weigh_reaction(&mut self, name: &str, combo: &str, owner: Window) -> Res<()> {
        let (exe, caption) = (self.exe(owner), self.os.title(owner));
        if !combo.is_empty() {
            self.refuse(if TERMINALS.contains(&exe.as_str()) { "You didn't ask for a command to be run".into() } else { String::new() })?;
            self.shield_key(combo, owner)?;
            return if risk_of_keys(combo, &exe, &caption) { self.approve(&format!("Press {} at the signal in {}", title(combo), cut(&caption, 60)), "") } else { Ok(()) };
        }
        let risk = risk_of_click(name, &exe, "button", false);
        let why = self.shield.click(name, "button", risk);
        self.refuse(why)?;
        if risk { self.approve(&format!("Click \"{}\" at the signal in {}", cut(name, 80), cut(&caption, 60)), "") } else { Ok(()) }
    }

    pub fn do_react(&mut self, action: &Step) -> Res<()> {
        let anywhere = !super::mouse::has_spot(action);
        let cue = action["cue"].as_str().unwrap_or("change").to_string();
        let combo = if text_of(action).is_empty() { String::new() } else { normal_combo(text_of(action)) };
        let aimed = if anywhere { None } else { Some(self.target(action)?) };
        let (mut spot, name) = aimed.map_or((None, String::new()), |aimed| (Some(aimed.spot), aimed.name));
        let mut owner = self.guard()?;
        let codes = if combo.is_empty() { Vec::new() } else { parse_keys(&combo)? };
        if self.front() != owner && (anywhere || !combo.is_empty() && !self.in_use()) || spot.is_some_and(|spot| self.covered(spot)) {
            self.os.raise(owner);
            self.pause(0.2)?;
        }
        let mut target = Target::default();
        if let Some(spot) = spot {
            (target, owner) = self.window_at(spot)?;
        }
        self.weigh_reaction(&name, &combo, owner)?;
        let edge = self.board_rect(owner)?;
        let area = match spot {
            Some(spot) => self.watched_box(action, spot, edge)?,
            None => edge,
        };
        let rest = if anywhere { (edge.0 + 40, edge.3 - 40) } else { (area.2 + 40, area.3 + 40) };
        self.glide(rest, false)?;
        let mut wide_eye = anywhere.then(|| AnyCue::new(&cue, self.os.own_boxes().into_iter().map(|one| (one.0 - area.0, one.1 - area.1, one.2 - area.0, one.3 - area.1)).collect()));
        let mut spot_eye = SpotCue::new(&cue);
        let (wanted, began) = (many(action, 1), clock());
        let (mut hits, mut seen) = (0, began);
        while hits < wanted {
            self.check()?;
            let now = clock();
            if now - seen > 60.0 || now - began > 600.0 || !self.alive(owner) {
                break;
            }
            let frame = self.grab(area)?;
            let sign = wide_eye.as_mut().map_or_else(|| spot_eye.see(&frame, now), |eye| eye.see(&frame, now));
            if sign == Sign::Quiet {
                nap(1);
                continue;
            }
            if let Some(at) = wide_eye.as_ref().and_then(|eye| eye.spot).filter(|_| combo.is_empty()) {
                let at = (area.0 + at.0, area.1 + at.1);
                let (found, top) = self.window_at(at)?;
                if top != owner {
                    break;
                }
                (spot, target) = (Some(at), found);
            }
            if sign == Sign::Next || anywhere && combo.is_empty() {
                let name = spot.and_then(|spot| self.named_at(spot)).map_or(String::new(), |aimed| aimed.name);
                self.weigh_reaction(&name, &combo, owner)?;
            }
            match spot {
                _ if !combo.is_empty() => self.press(&codes)?,
                Some(spot) => self.post_click(target, spot, Button::Left, 1)?,
                None => {}
            }
            seen = clock();
            if sign == Sign::Act {
                hits += 1;
                self.show(Show::Press(spot.unwrap_or(rest)));
                self.act(format!("Reacted {hits} time{}", if hits > 1 { "s" } else { "" }));
            }
        }
        let signal = if cue == "change" { "changed".into() } else { format!("turned {cue}") };
        if hits == 0 {
            return wrong(format!("Nothing {signal} there in {} seconds. It may need to be started first", (clock() - began).round()));
        }
        if hits < wanted {
            self.remarks.push(format!("Reacted {hits} of {wanted} times, then nothing {signal} again."));
        }
        self.follow();
        Ok(())
    }

    fn press_now(&mut self, button: &Element) -> Res<()> {
        let (at, users) = (button.middle(), self.front());
        self.jump(at, 0.05);
        if !button.node.as_ref().is_some_and(|node| use_node(node, "button", 1)) {
            let target = self.window_at(at)?.0;
            self.post_click(target, at, Button::Left, 1)?;
        }
        self.show(Show::Press(at));
        self.hand_back(users);
        Ok(())
    }

    fn onward<'e>(&mut self, mut found: impl Iterator<Item = &'e Element>, owner: Window, there: &mut Shown) -> Res<bool> {
        let Some(button) = found.find(|one| one.kind == "button" && GO_ON.is(&one.name) && !there.contains(&(one.name.clone(), one.rect))) else { return Ok(false) };
        there.insert((button.name.clone(), button.rect));
        self.weigh_reaction(&button.name, "", owner)?;
        self.press_now(button)?;
        self.pause(0.1)?;
        Ok(true)
    }

    fn everything(&mut self, owner: Window) -> Vec<Element> {
        let found = self.scan_of(owner);
        let seen = self.unlabelled(&found);
        found.into_iter().chain(seen).map(|one| one.1).collect()
    }

    pub fn do_repeat(&mut self, action: &Step) -> Res<()> {
        let owner = self.guard()?;
        let (mut held, mut count, mut sent, mut there): (BTreeMap<String, Element>, u64, f64, Option<Shown>) = Default::default();
        let began = clock();
        let mut moved = began;
        while count < many(action, 1) && clock() - moved < 60.0 {
            self.check()?;
            let found = self.numbered(owner);
            let now = placed(found.values());
            let mut known = there.map_or_else(|| now.clone(), |there| there.intersection(&now).cloned().collect());
            let shown: BTreeMap<String, Element> = found.values().filter(|one| SAYING.contains(&one.kind) && !one.name.is_empty()).map(|one| (one.name.clone(), one.clone())).collect();
            let field = found.iter().find(|(_, one)| one.kind == "edit" && !shield::ADDRESS_BAR.found(&one.name) && !shield::SEARCH_BOX.found(&one.name));
            let gone = held.values().filter(|one| field.is_some() && !shown.contains_key(&one.name)).max_by_key(|one| one.rect.3 - one.rect.1);
            if let (Some((number, _)), Some(answer)) = (field, gone) {
                let (number, answer) = (*number, answer.name.clone());
                self.elements = found.into_iter().collect();
                self.do_fill(&Step::from_iter([("id".to_string(), Value::from(number)), ("text".to_string(), Value::from(answer))]))?;
                self.do_key("enter")?;
                held.clear();
                count += 1;
                sent = clock();
                moved = sent;
                self.act(format!("Remembered {count}"));
            } else if let Some((_, one)) = field {
                if sent > 0.0 && !one.value.is_empty() && clock() - sent > 1.5 {
                    return wrong(format!("Typed {}, but enter didn't hand it in", cut(&one.value, 60)));
                }
                if held.is_empty() && sent == 0.0 && clock() - began > 6.0 {
                    return wrong("The answer box was already up, so what showed went by before I looked. Start it again in the same call");
                }
                self.pause(0.03)?;
            } else if self.onward(found.values(), owner, &mut known)? {
                held.clear();
                moved = clock();
            } else {
                if !shown.keys().eq(held.keys()) {
                    moved = clock();
                }
                held = shown;
                self.pause(0.03)?;
            }
            there = Some(known);
        }
        if count == 0 {
            return wrong("Nothing showed and then went away here");
        }
        self.told.clear();
        self.remarks.push(format!("Wrote back {count}."));
        Ok(())
    }

    pub fn do_order(&mut self, action: &Step) -> Res<()> {
        let owner = self.guard()?;
        self.weigh_reaction("1", "", owner)?;
        let (mut count, mut last, mut steady, mut there) = (0, Vec::new(), Vec::new(), None::<Shown>);
        let mut moved = clock();
        while count < many(action, 1) && clock() - moved < 8.0 {
            self.check()?;
            let found = self.everything(owner);
            let now = placed(found.iter());
            let mut known = there.map_or_else(|| now.clone(), |there| there.intersection(&now).cloned().collect());
            let row = in_order(&found);
            let board: Vec<(String, Rect)> = row.iter().map(|one| (one.name.clone(), one.rect)).collect();
            if !board.is_empty() && board == steady && board != last {
                for one in &row {
                    self.click_fast(one.middle(), owner, 0.03, "Another window is in the way")?;
                    self.pause(0.04)?;
                }
                count += 1;
                last = board.clone();
                moved = clock();
                self.act(format!("Clicked {} in order", row.len()));
            } else if board.is_empty() && self.onward(found.iter(), owner, &mut known)? {
                last.clear();
                moved = clock();
            } else {
                if board.is_empty() {
                    last.clear();
                }
                self.pause(0.05)?;
            }
            (steady, there) = (board, Some(known));
        }
        if count == 0 {
            return wrong("I can't see numbers or letters to click in order");
        }
        self.told.clear();
        self.remarks.push(format!("Clicked {count} set{} in order.", if count > 1 { "s" } else { "" }));
        Ok(())
    }

    fn face_at(&mut self, spot: Spot) -> Res<String> {
        let frame = self.grab((spot.0 - 48, spot.1 - 48, spot.0 + 48, spot.1 + 48))?;
        Ok(self.faces.name(&frame))
    }

    pub fn do_recall(&mut self, action: &Step) -> Res<()> {
        let mut pick = |key: &str| self.element(action[key].as_u64().unwrap_or(0) as u32);
        let (known, new) = (pick("known")?, pick("new")?);
        let shown = id_of(action).map(|id| self.element(id)).transpose()?;
        let spot = if shown.is_none() { Some(self.point(action)?) } else { None };
        let owner = self.guard()?;
        for button in [&known, &new] {
            self.weigh_reaction(&button.name, "", owner)?;
        }
        if spot.is_some_and(|spot| self.covered(spot)) {
            self.os.raise(owner);
            self.pause(0.2)?;
        }
        let by_eye = [shown.as_ref(), Some(&known), Some(&new)].into_iter().flatten().any(|one| one.kind == "word");
        if self.past.is_empty() {
            self.faces = Faces::default();
        }
        let (mut came, mut last, mut before): (HashSet<String>, String, Vec<String>) = (self.past.clone(), String::new(), Vec::new());
        let (began, wanted, mut count) = (clock(), many(action, 500), 0);
        let mut moved = began;
        while count < wanted && clock() - began < 1800.0 {
            self.check()?;
            let found = if by_eye { self.everything(owner) } else { self.scan_of(owner).into_iter().map(|one| one.1).collect() };
            let now = match (spot, &shown) {
                (Some(spot), _) => self.face_at(spot)?,
                (None, Some(shown)) => in_place_of(shown, &found, [&known.name, &new.name]),
                _ => String::new(),
            };
            let button = |wanted: &Element| found.iter().find(|one| one.kind == wanted.kind && one.name == wanted.name);
            let mut words: Vec<String> = found.iter().map(|one| one.name.clone()).collect();
            words.sort_unstable();
            let (Some(old_button), Some(new_button)) = (button(&known), button(&new)).to_owned() else {
                if clock() - moved > 2.5 {
                    break;
                }
                self.pause(0.03)?;
                continue;
            };
            if now.is_empty() || now == last && words == before {
                if clock() - moved > 2.5 {
                    break;
                }
                self.pause(0.03)?;
                continue;
            }
            if now == last && clock() - moved < 1.2 {
                self.pause(0.03)?;
                continue;
            }
            let chosen = if came.contains(&now) { old_button } else { new_button };
            self.press_now(chosen)?;
            came.insert(now.clone());
            count += 1;
            (last, before, moved) = (now, words, clock());
            self.act(format!("Remembering, {} so far", came.len()));
        }
        if count == 0 {
            return wrong("Nothing to answer is showing there");
        }
        self.past = if count >= wanted { came } else { HashSet::new() };
        self.told.clear();
        self.remarks.push(format!("Answered {count}."));
        Ok(())
    }

    pub fn do_picture(&mut self, svg: &str) -> Res<()> {
        let asked = self.shield.asked.to_lowercase();
        if rx!(r"\b(?:click|press|tap|select)\b").found(&asked) && !rx!(r"\b(?:draw|sketch|make|create|design|add|put|picture|image|logo)").found(&asked) {
            return wrong("They asked to click something already there, not to draw. Use shot to find it");
        }
        let window = self.guard()?;
        if self.exe(window) != PAINT {
            let picture = crate::pictures::render(svg, crate::pictures::SIZE)?;
            let _lent = self.os.lend(&picture)?;
            self.press(&[17, 86])?;
            return self.pause(0.4);
        }
        let size = self.scan().into_iter().filter(|one| one.1.kind == "text").find_map(|one| {
            let found = rx!(r"\D*(\d+)\D+(\d+)\D*px\D*").full(&one.1.name)?;
            Some((found.at(1).parse::<u32>().ok()?.clamp(1, 4000), found.at(2).parse::<u32>().ok()?.clamp(1, 4000)))
        });
        let picture = crate::pictures::render(svg, size.unwrap_or(crate::pictures::SIZE))?;
        self.glide(crate::marks::middle_of(self.os.rect(window).unwrap_or_default()), false)?;
        {
            let _lent = self.os.lend(&picture)?;
            if !self.os.paste_over(window) {
                self.press(&parse_keys("ctrl+a")?)?;
                self.press(&[17, 86])?;
                self.pause(0.4)?;
            }
        }
        self.note_sure(false, move |pc| pc.press_in(window, "ctrl+z"));
        self.take_pencil()?;
        self.pause(0.1)
    }

    fn take_pencil(&mut self) -> Res<()> {
        let pencil = self.scan().into_iter().map(|one| one.1).find(|one| one.name == "Pencil").and_then(|one| one.node);
        if let Some(pencil) = pencil {
            let users = self.front();
            use_node(&pencil, "button", 1);
            self.tool = "Pencil".into();
            self.pause(0.1)?;
            self.hand_back(users);
        }
        Ok(())
    }

    pub fn ready_to_paint(&mut self) -> Res<()> {
        if self.exe(self.window) == PAINT && self.tool.is_empty() && !self.scan().iter().any(|(_, one)| PAINT_TOOLS.contains(&one.name.as_str()) && !one.state.is_empty()) {
            self.take_pencil()?;
        }
        Ok(())
    }

    pub fn draw_strokes(&mut self, strokes: Strokes) -> Res<()> {
        let mut placed = Vec::new();
        for points in strokes {
            let (target, top) = self.window_at(whole(points[0]))?;
            for spot in points.iter().step_by((points.len() / 8).max(1)) {
                if self.window_at(whole(*spot))?.1 != top {
                    return wrong("That goes outside the window");
                }
            }
            placed.push((target, points));
        }
        for (target, points) in placed {
            let path: Vec<Spot> = puzzles::along(&points, 5.0).into_iter().map(whole).collect();
            self.glide(path[0], false)?;
            self.sent();
            self.os.mouse(target, Mouse::Move { held: None }, path[0], &[]);
            self.os.mouse(target, Mouse::Down { button: Button::Left, again: false }, path[0], &[]);
            let mut at = path[0];
            let result: Res<()> = path.iter().try_for_each(|spot| {
                self.check()?;
                at = *spot;
                self.os.mouse(target, Mouse::Move { held: Some(Button::Left) }, at, &[]);
                self.jump(at, 0.008);
                nap(6);
                Ok(())
            });
            self.os.mouse(target, Mouse::Up { button: Button::Left }, at, &[]);
            self.sent();
            result?;
            self.pause(0.03)?;
        }
        self.follow();
        Ok(())
    }

    pub fn do_trace(&mut self, action: &Step) -> Res<()> {
        self.guard()?;
        self.ready_to_paint()?;
        let mut strokes: Strokes = Vec::new();
        for stroke in action["strokes"].as_array().into_iter().flatten() {
            let mut points = Vec::new();
            for spot in stroke[1].as_array().into_iter().flatten().filter_map(Value::as_object) {
                let spot = self.target(spot)?.spot;
                points.push((spot.0 as f64, spot.1 as f64));
            }
            if points.is_empty() {
                continue;
            }
            if let (Some(wide), Some(tall)) = (stroke[2][0].as_f64(), stroke[2][1].as_f64()) {
                let scale = self.view.map_or(1.0, |view| view.2 as f64 / self.shot.0 as f64);
                points = puzzles::around(points[0], wide * scale, tall * scale);
            }
            strokes.push(points);
        }
        self.draw_strokes(strokes)
    }

    pub fn do_maze(&mut self, action: &Step) -> Res<()> {
        let (start, end) = (self.target(action)?.spot, self.target(&landing(action))?.spot);
        let owner = self.window_at(start)?.1;
        let area = self.board_rect(owner)?;
        let frame = self.grab(area)?;
        let path = puzzles::way(&frame, (start.0 - area.0, start.1 - area.1), (end.0 - area.0, end.1 - area.1))?;
        self.draw_strokes(vec![path.into_iter().map(|(x, y)| ((x + area.0) as f64, (y + area.1) as f64)).collect()])
    }

    pub fn do_mash(&mut self, action: &Step) -> Res<()> {
        let count = many(action, 1);
        if !text_of(action).is_empty() {
            let combo = normal_combo(text_of(action));
            let (owner, codes) = (self.guard()?, parse_keys(&combo)?);
            self.weigh_reaction("", &combo, owner)?;
            for _ in 0..count {
                if self.guard()? != owner {
                    break;
                }
                self.press(&codes)?;
            }
            return Ok(());
        }
        let aimed = self.target(action)?;
        let (target, owner) = self.window_at(aimed.spot)?;
        self.weigh_reaction(&aimed.name, "", owner)?;
        self.glide(aimed.spot, false)?;
        for number in 0..count {
            if number % 10 == 0 && (!self.alive(owner) || self.window_at(aimed.spot)?.1 != owner) {
                self.remarks.push(format!("Pressed it {number} times, then something else was there."));
                break;
            }
            self.post_click(target, aimed.spot, Button::Left, 1)?;
            self.pause(0.015)?;
        }
        self.follow();
        Ok(())
    }

    pub fn do_solve(&mut self, action: &Step) -> Res<()> {
        let kind = action["kind"].as_str().unwrap_or("");
        let Some((_, solve)) = puzzles::KINDS.iter().find(|one| one.0 == kind) else { return refused(format!("I can't solve {kind}")) };
        let said = solve(text_of(action))?;
        self.remarks.push(format!("{said}."));
        Ok(())
    }
}

fn in_place_of(was: &Element, found: &[Element], others: [&String; 2]) -> String {
    let off = |one: &Element| {
        let (a, b) = (one.rect, was.rect);
        (a.0 - b.0).abs().min((a.0 + a.2 - b.0 - b.2).abs() / 2) + (a.1 + a.3 - b.1 - b.3).abs() / 2
    };
    let close = found.iter().filter(|one| one.kind == was.kind && !one.name.is_empty() && !others.contains(&&one.name) && off(one) < 60);
    close.min_by_key(|one| off(one)).map_or(String::new(), |one| one.name.clone())
}
