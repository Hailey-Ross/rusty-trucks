//! The reward summary and milestone card natives (FERewardSummary, research b873 §4, b899 §1.1 / 1.2) and the
//! teammate card's (FE 66, research b1259).
//! Details: docs/hails-additions/43-career.md#change-the-reward-presentation-careerpresentationrs
use crate::apt_vm::{Value, Vm};
use skate_core::career::presentation::{Card, SummaryView};

#[derive(Clone, Default)]
pub struct RewardSummaryHost {
    pub view: SummaryView,
    /// The countdown the summary shows ("Going to Rewards in {0}").
    pub timer: f64,
    /// The teammate card on the stage.
    pub teammate: Option<TeammateView>,
    /// Rows picked on it this update (`Game.OnMenuSelect`).
    pub picks: Vec<i64>,
}

/// What the teammate card's movie asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TeammateView {
    pub card: skate_core::career::presentation::TeammateCard,
    /// Team members, the player included.
    pub members: usize,
    pub team_name: String,
    /// The team logo's asset name.
    pub logo: String,
    /// The card has the menu callbacks (no other front-end screen is on top of it).
    pub on_top: bool,
}

impl RewardSummaryHost {
    /// The teammate card's natives: `TeamManagement` (registrar 825C3498) and its menu's callbacks.
    fn teammate_call(&mut self, vm: &mut Vm, object: &str, method: &str, args: &[Value]) -> Result<Option<Value>, String> {
        let Some(t) = &self.teammate else { return Ok(None) };
        let row = || args.get(1).map_or(-1, |v| i64::from(crate::apt_vm::to_integer(v)));
        Ok(Some(match (object, method) {
            // 825C36B0: [members, team name, logo asset, member photos...]. NOT RETAIL YET: no photos (none is taken
            // of a teammate).
            ("TeamManagement", "GetTeamData") => {
                let mut items = vec![Value::Number(t.members as f64), Value::Text(format!("#{}", t.team_name)), Value::Text(t.logo.clone())];
                items.extend((0..t.members).map(|_| Value::Text(String::new())));
                Value::Object(vm.array(items)?)
            }
            ("TeamManagement", "Unlock_GetTeammateToEdit") => Value::Number(t.card.n as f64),
            ("TeamManagement", "GetIsUnlockScreenInTransition") => Value::Bool(t.card.hidden()),
            ("Game", "OnMenuGetItemEnabled") if t.on_top => Value::Bool(t.card.enabled(row())),
            ("Game", "OnMenuHilight") if t.on_top => Value::Undefined,
            ("Game", "OnMenuSelect") if t.on_top => {
                let row = row();
                self.picks.push(row);
                Value::Undefined
            }
            _ => return Ok(None),
        }))
    }

    /// A FERewardSummary or teammate card member call; None for anything else.
    pub fn call(&mut self, vm: &mut Vm, object: &str, method: &str, args: &[Value]) -> Result<Option<Value>, String> {
        if let Some(value) = self.teammate_call(vm, object, method, args)? {
            return Ok(Some(value));
        }
        if object != "FERewardSummary" {
            return Ok(None);
        }
        let v = &self.view;
        let n = |x: u64| Value::Number(x as f64);
        Ok(Some(match method {
            "GetTimerValue" => Value::Number(self.timer),
            "GetNextBoardSaleMilestone" => Value::Number(v.next_milestone),
            "GetPrevBoardSaleMilestone" => Value::Number(v.prev_milestone),
            "GetBaseCashReward" => n(v.totals.cash_owned),
            "GetKilledBonusCashReward" => n(v.totals.cash_killed),
            "GetOnlineBoardSalesReward" => n(0),
            "GetOwnedBoardSalesReward" => n(v.totals.sales_owned),
            "GetKilledBoardSalesReward" => n(v.totals.sales_killed),
            "GetTotalCash" => n(v.total_cash),
            "GetTotalBoardSales" => n(v.total_sales),
            "GetUnlockCategoryNames" => {
                let titles = v.tabs.iter().map(|(t, _)| Value::Text(t.title.clone())).collect();
                Value::Object(vm.array(titles)?)
            }
            "GetUnlockCategoryIDs" => {
                let ids = v.tabs.iter().map(|(t, _)| Value::Text(t.id.clone())).collect();
                Value::Object(vm.array(ids)?)
            }
            // UNLOCKDATA_DESC 0 / ICON 1 / ONLINE 2.
            "GetUnlocksInCategory" => match self.tab(args) {
                Some((_, rows)) => {
                    let online = rows.iter().map(|_| Value::Bool(false)).collect();
                    columns(vm, rows, |c| &c.title, |c| &c.image, Some(online))?
                }
                None => columns(vm, &[], |c| &c.title, |c| &c.image, Some(Vec::new()))?,
            },
            "IsCategoryShownAsList" => Value::Bool(self.tab(args).is_some_and(|(t, _)| t.list)),
            // MILESTONE_UNLOCK_NAME 0 / ICON_PATH 1 / DESCRIPTION 2.
            "GetMilestoneUnlockInfo" => {
                let desc = v.milestones.iter().map(|c| Value::Text(c.description.clone())).collect();
                columns(vm, &v.milestones, |c| &c.title, |c| &c.image, Some(desc))?
            }
            _ => return Ok(None),
        }))
    }

    /// The tab a call names: its index or its id.
    fn tab(&self, args: &[Value]) -> Option<&(skate_core::career::presentation::Tab, Vec<Card>)> {
        match args.first()? {
            Value::Number(i) if *i >= 0.0 => self.view.tabs.get(*i as usize),
            Value::Text(id) => self.view.tabs.iter().find(|(t, _)| &t.id == id),
            _ => None,
        }
    }
}

/// Three parallel arrays: first, second, and the third column.
fn columns(vm: &mut Vm, cards: &[Card], a: fn(&Card) -> &String, b: fn(&Card) -> &String, third: Option<Vec<Value>>)
    -> Result<Value, String> {
    let first = cards.iter().map(|c| Value::Text(a(c).clone())).collect();
    let second = cards.iter().map(|c| Value::Text(b(c).clone())).collect();
    let mut out = vec![Value::Object(vm.array(first)?), Value::Object(vm.array(second)?)];
    if let Some(third) = third {
        out.push(Value::Object(vm.array(third)?));
    }
    Ok(Value::Object(vm.array(out)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::career::presentation::Tab;

    fn host() -> RewardSummaryHost {
        let card = |t: &str| Card { title: t.into(), image: format!("{t}.img"), description: format!("{t}.desc") };
        let tab = Tab { id: "gear".into(), title: "ID_REWARD_TAB_GEAR".into(), list: true, kinds: vec![5] };
        let mut view = SummaryView { tabs: vec![(tab, vec![card("shoe")])], milestones: vec![card("m1"), card("m2")], ..Default::default() };
        view.totals.cash_owned = 500;
        RewardSummaryHost { view, timer: 3.0, ..Default::default() }
    }

    fn item(vm: &mut Vm, v: &Value, i: &str) -> Value {
        match v {
            Value::Object(id) => vm.get(*id, i),
            _ => panic!("not an array"),
        }
    }

    #[test]
    fn summary_natives_answer_from_the_view() {
        let mut h = host();
        let mut vm = Vm::new();
        assert_eq!(h.call(&mut vm, "FERewardSummary", "GetBaseCashReward", &[]).unwrap(), Some(Value::Number(500.0)));
        let names = h.call(&mut vm, "FERewardSummary", "GetUnlockCategoryNames", &[]).unwrap().unwrap();
        assert_eq!(item(&mut vm, &names, "0"), Value::Text("ID_REWARD_TAB_GEAR".into()));
        let rows = h.call(&mut vm, "FERewardSummary", "GetUnlocksInCategory", &[Value::Number(0.0)]).unwrap().unwrap();
        let icons = item(&mut vm, &rows, "1");
        assert_eq!(item(&mut vm, &icons, "0"), Value::Text("shoe.img".into()));
        assert_eq!(h.call(&mut vm, "FERewardSummary", "IsCategoryShownAsList", &[Value::Text("gear".into())]).unwrap(),
            Some(Value::Bool(true)));
        assert_eq!(h.call(&mut vm, "Progression", "GetTotalCash", &[]).unwrap(), None);
    }

    #[test]
    fn the_teammate_card_answers_its_rows_and_teammate_only_while_it_shows() {
        use skate_core::career::presentation::TeammateCard;
        let mut h = host();
        let mut vm = Vm::new();
        let n = Value::Number;
        assert_eq!(h.call(&mut vm, "Game", "OnMenuSelect", &[n(0.0), n(2.0)]).unwrap(), None);
        assert_eq!(h.call(&mut vm, "TeamManagement", "GetTeamData", &[]).unwrap(), None);
        h.teammate = Some(TeammateView { card: TeammateCard::new(2, false), members: 3, team_name: "Shred Co".into(), logo: "logo_a".into(), on_top: true });
        assert_eq!(h.call(&mut vm, "TeamManagement", "Unlock_GetTeammateToEdit", &[]).unwrap(), Some(n(2.0)));
        assert_eq!(h.call(&mut vm, "TeamManagement", "GetIsUnlockScreenInTransition", &[]).unwrap(), Some(Value::Bool(false)));
        let data = h.call(&mut vm, "TeamManagement", "GetTeamData", &[]).unwrap().unwrap();
        assert_eq!((item(&mut vm, &data, "0"), item(&mut vm, &data, "2")), (n(3.0), Value::Text("logo_a".into())));
        assert_eq!(item(&mut vm, &data, "5"), Value::Text(String::new()), "teammate 2's photo slot");
        let enabled: Vec<_> = (0..3).map(|r| h.call(&mut vm, "Game", "OnMenuGetItemEnabled", &[n(0.0), n(f64::from(r))]).unwrap().unwrap()).collect();
        assert_eq!(enabled, [Value::Bool(false), Value::Bool(true), Value::Bool(true)]);
        h.call(&mut vm, "Game", "OnMenuSelect", &[n(0.0), n(1.0)]).unwrap();
        assert_eq!(h.picks, [1]);
        h.teammate.as_mut().unwrap().on_top = false;
        assert_eq!(h.call(&mut vm, "Game", "OnMenuSelect", &[n(0.0), n(1.0)]).unwrap(), None, "a screen on top takes it");
    }

    #[test]
    fn milestone_info_is_three_parallel_arrays() {
        let mut h = host();
        let mut vm = Vm::new();
        let info = h.call(&mut vm, "FERewardSummary", "GetMilestoneUnlockInfo", &[]).unwrap().unwrap();
        let desc = item(&mut vm, &info, "2");
        assert_eq!(item(&mut vm, &desc, "1"), Value::Text("m2.desc".into()));
    }
}
