//! Exhaustive confirmation contract across every ordered input command, domain
//! command, and outliner order.
//!
//! Every command enum is matched without wildcard arms so adding any new
//! command or sub-order variant fails compilation until its vanilla
//! confirmation behavior and RVA are explicitly classified here.
use crate::publication::OrderedCommand;
use eu4_harmony_core_domain::{
    builders, development, dialogs, foreign, governance, internal, mechanics, outliner, provinces, units, ConfirmDialog, ConfirmPrompt, DomainCommand,
    GameText, ProvinceId, Tag,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfirmationPolicy {
    /// Vanilla always opens a confirmation window (`CountryMessage` when
    /// `country_message` is true, `DefaultConfirm` otherwise) before posting.
    Required { country_message: bool, vanilla_rva: usize },
    /// Vanilla opens a confirmation window conditionally (for example only when
    /// raising war taxes, when a modifier key is not held, or when a shared
    /// serialized variant carries both confirmed and immediate sub-commands).
    Conditional { vanilla_rva: usize },
    /// Vanilla posts the command immediately on click, commit, or modal submit.
    ImmediateInVanilla { vanilla_rva: usize },
}

impl ConfirmationPolicy {
    const fn vanilla_rva(self) -> usize {
        match self {
            Self::Required { vanilla_rva, .. } | Self::Conditional { vanilla_rva } | Self::ImmediateInVanilla { vanilla_rva } => vanilla_rva,
        }
    }
}

fn ordered_command_policy(cmd: &OrderedCommand) -> ConfirmationPolicy {
    match cmd {
        OrderedCommand::AiPreferences { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xfad4a0 },
        OrderedCommand::Domain { command, .. } => domain_command_policy(command),
        OrderedCommand::Outliner { order, .. } => outliner_order_policy(*order),
        OrderedCommand::ConfirmMissionCancelMove(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x10a1a20 },
        OrderedCommand::ChangeSpeed(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x12789a0 },
        OrderedCommand::CancelUnitMission { .. } => ConfirmationPolicy::Conditional { vanilla_rva: 0x10a1a20 },
        OrderedCommand::MoveUnits { .. } => ConfirmationPolicy::Conditional { vanilla_rva: 0x10a1a20 },
        OrderedCommand::SelectEventOption { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xf54e90 },
        OrderedCommand::ExecuteDecision { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xf416f0 },
        OrderedCommand::ColonialMaintenance { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x5d9d50 },
        OrderedCommand::RootOutCorruption { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x5dbfd0 },
        OrderedCommand::MissionaryMaintenance { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x5da120 },
        OrderedCommand::LandNavalMaintenance { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x5d9880 },
        OrderedCommand::CustomButton(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x149a9e0 },
        OrderedCommand::Written { .. } => ConfirmationPolicy::Conditional { vanilla_rva: 0x14c6290 },
    }
}

fn domain_command_policy(cmd: &DomainCommand) -> ConfirmationPolicy {
    match cmd {
        DomainCommand::Development(c) => development_policy(c),
        DomainCommand::Governance(c) => governance_policy(c),
        DomainCommand::Foreign(c) => foreign_order_policy(&c.order),
        DomainCommand::Internal(c) => internal_policy(c),
        DomainCommand::Mechanic(c) => mechanics_window_policy(c.window),
        DomainCommand::Provinces(c) => provinces_action_policy(c.action),
        DomainCommand::Units(c) => units_action_policy(c.action),
        DomainCommand::Builders(c) => builders_action_policy(&c.action),
        DomainCommand::Dialogs(c) => dialogs_policy(c),
    }
}

const fn outliner_order_policy(order: outliner::Order) -> ConfirmationPolicy {
    match order {
        outliner::Order::CancelArmyRecruitment => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x12a7ab0 },
        outliner::Order::CancelNavyRecruitment => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x12a92c0 },
        outliner::Order::RecallMissionary => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x129d390 },
        outliner::Order::CancelBuilding => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1295780 },
        outliner::Order::RecallMerchant => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x12b08d0 },
        outliner::Order::RecallDiplomat => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x12bc820 },
        outliner::Order::StopAutomation => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x12bc820 },
        outliner::Order::RecallColonist => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x12aa8f0 },
        outliner::Order::CancelCulture => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x129d390 },
        outliner::Order::CancelCore => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x129d390 },
    }
}

fn development_policy(cmd: &development::Command) -> ConfirmationPolicy {
    match cmd {
        development::Command::WarTaxes { .. } => ConfirmationPolicy::Conditional { vanilla_rva: 0xeb8ab0 },
        development::Command::Written(_) => ConfirmationPolicy::Conditional { vanilla_rva: 0xeb8ab0 },
        development::Command::TakeLoan => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xeb92e0 },
        development::Command::Debase(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xeb9740 },
        development::Command::Repay(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xeba180 },
        development::Command::RepayAll => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xeb9da0 },
        development::Command::Bankruptcy => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xeba570 },
        development::Command::ReduceInflation => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xeb90a0 },
        development::Command::Research { .. } => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xffd5b0 },
        development::Command::Embrace(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x10002d0 },
        development::Command::Choose { .. } => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xfa4ff0 },
        development::Command::Buy { .. } => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xfa5670 },
    }
}

const fn advisor_order_policy(order: governance::AdvisorOrder) -> ConfirmationPolicy {
    match order {
        governance::AdvisorOrder::Hire(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xec8c80 },
        governance::AdvisorOrder::Dismiss(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xec8f00 },
        governance::AdvisorOrder::Fire => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xec9370 },
        governance::AdvisorOrder::Promote => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xec9590 },
    }
}

const fn royal_action_policy(action: governance::RoyalAction) -> ConfirmationPolicy {
    match action {
        governance::RoyalAction::Abdicate => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xec97b0 },
        governance::RoyalAction::Extend => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xec9c70 },
        governance::RoyalAction::Disinherit => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xec9a10 },
        governance::RoyalAction::Introduce => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xec9eb0 },
        governance::RoyalAction::Support => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xeca330 },
    }
}

const fn revolution_order_policy(order: governance::RevolutionOrder) -> ConfirmationPolicy {
    match order {
        governance::RevolutionOrder::Embrace => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xf70440 },
        governance::RevolutionOrder::Claim { .. } => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xf70620 },
    }
}

fn governance_policy(cmd: &governance::Command) -> ConfirmationPolicy {
    match cmd {
        governance::Command::Focus { .. } => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xeca0e0 },
        governance::Command::Advisor { order, .. } => advisor_order_policy(*order),
        governance::Command::Succession(s) => royal_action_policy(s.action()),
        governance::Command::Revolution(r) => revolution_order_policy(*r),
        governance::Command::Written(_) => ConfirmationPolicy::Conditional { vanilla_rva: 0xf27270 },
        governance::Command::Interaction { .. } => ConfirmationPolicy::Conditional { vanilla_rva: 0x10ca8b0 },
    }
}

fn foreign_order_policy(order: &foreign::Order) -> ConfirmationPolicy {
    match order {
        foreign::Order::PromoteInvestments { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x104a1e0 },
        foreign::Order::Rival { .. } => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xf163f0 },
        foreign::Order::Feedback { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xf17b20 },
        foreign::Order::Written(_) => ConfirmationPolicy::Conditional { vanilla_rva: 0x10474f0 },
        foreign::Order::Interaction(_) => ConfirmationPolicy::Conditional { vanilla_rva: 0x103c7c0 },
        foreign::Order::SubjectChoice(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x10e5890 },
        foreign::Order::Release { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x10e6390 },
    }
}

const fn rebel_kind_policy(kind: internal::rebels::Kind) -> ConfirmationPolicy {
    match kind {
        internal::rebels::Kind::AcceptDemands => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xf99970 },
        internal::rebels::Kind::Stability => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xf9b450 },
        internal::rebels::Kind::HarshTreatment => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xf9e460 },
        internal::rebels::Kind::ProvokeRevolt => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xf9a420 },
        internal::rebels::Kind::BuildCore => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xf9bc00 },
        internal::rebels::Kind::SendMissionary => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xf9c370 },
        internal::rebels::Kind::ChangeCulture => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xf9cb10 },
    }
}

fn internal_policy(cmd: &internal::Command) -> ConfirmationPolicy {
    match cmd {
        internal::Command::Written(_) => ConfirmationPolicy::Conditional { vanilla_rva: 0x105d880 },
        internal::Command::Leader(_) => ConfirmationPolicy::Conditional { vanilla_rva: 0xfab020 },
        internal::Command::PickAncestor(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1061550 },
        internal::Command::ClaimDefender { .. } => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xfe2850 },
        internal::Command::Rebel(order) => rebel_kind_policy(order.kind),
        internal::Command::Aspect(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xfdc0f0 },
        internal::Command::Decision { .. } => ConfirmationPolicy::Conditional { vanilla_rva: 0xf416f0 },
    }
}

const fn mechanics_window_policy(window: mechanics::Window) -> ConfirmationPolicy {
    match window {
        mechanics::Window::Ages => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xded390 },
        mechanics::Window::Empire => ConfirmationPolicy::Conditional { vanilla_rva: 0x1115790 },
        mechanics::Window::Celestial => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xe29770 },
        mechanics::Window::Papacy => ConfirmationPolicy::Conditional { vanilla_rva: 0x12d69f0 },
        mechanics::Window::Parliament => ConfirmationPolicy::Conditional { vanilla_rva: 0x12eff40 },
        mechanics::Window::Factions => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xf4d290 },
        mechanics::Window::GreatPowers => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1105670 },
        mechanics::Window::Natives => ConfirmationPolicy::Conditional { vanilla_rva: 0x125a210 },
        mechanics::Window::Blessings => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xe0d1b0 },
        mechanics::Window::ReligiousReforms => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x139d980 },
        mechanics::Window::TriggeredModifiers => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1425b70 },
        mechanics::Window::CountryHistory => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xdf5840 },
    }
}

const fn mechanics_action_policy(action: mechanics::Action) -> ConfirmationPolicy {
    match action {
        mechanics::Action::ResetDebate => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x12f0580 },
        mechanics::Action::GoldenEra => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xded8c0 },
        mechanics::Action::JoinEmpire => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1115790 },
        mechanics::Action::LeaveEmpire => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1115b80 },
        mechanics::Action::AddAll => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1116180 },
        mechanics::Action::Dismantle => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1115f00 },
        mechanics::Action::OfficialLeague => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1116530 },
        mechanics::Action::HereticLeague => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x11167c0 },
        mechanics::Action::Invest => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x12d69f0 },
        mechanics::Action::AppointCardinal => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x12d7840 },
        mechanics::Action::Council => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x12d8f10 },
        mechanics::Action::Indulgence => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x12d7c40 },
        mechanics::Action::ReformReligion => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x139de20 },
    }
}

const fn provinces_action_policy(action: provinces::Action) -> ConfirmationPolicy {
    use provinces::Action;
    match action {
        Action::Improve(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1373dc0 },
        Action::Exploit(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1374550 },
        Action::Core => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1377d50 },
        Action::StateCore(_) => ConfirmationPolicy::Conditional { vanilla_rva: 0x13426f0 },
        Action::Raise => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1376450 },
        Action::Lower => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13765b0 },
        Action::State => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1342320 },
        Action::Territory => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13429d0 },
        Action::Raze => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137c5b0 },
        Action::Missionary => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13767c0 },
        Action::Colonist => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xe39650 },
        Action::Expel(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xe3a0d0 },
        Action::RecallColonist => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xe39b40 },
        Action::SettlementGrowth { .. } => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137d410 },
        Action::AbandonColony => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0xe39b40 },
        Action::Migrate => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xe38810 },
        Action::AddTribalLand => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xe39190 },
        Action::Assault => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13aff60 },
        Action::Barrage => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13b00b0 },
        Action::NavalBarrage => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13b0250 },
        Action::Sortie => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13b03d0 },
        Action::MergeSiegeUnits => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13afd20 },
        Action::Collect => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13cb150 },
        Action::Transfer => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13cb2a0 },
        Action::Recall => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13cb3f0 },
        Action::ReassignMerchant { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13dc3d0 },
        Action::Steer(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13dc900 },
        Action::Policy(_) => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x13cba10 },
        Action::MoveCapital => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1375ab0 },
        Action::MovePort => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1375f80 },
        Action::Frontier => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137cf50 },
        Action::Occupation => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x137a100 },
        Action::HandOver(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1388ae0 },
        Action::Mothball(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x137a680 },
        Action::LockFort(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x137a7d0 },
        Action::Return(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1379c30 },
        Action::TradePost => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137c0a0 },
        Action::Abandon => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1378170 },
        Action::Claim => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137b2c0 },
        Action::StopIntegration(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137bb30 },
        Action::AlliedObjective(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1388eb0 },
        Action::Settle => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0xe38ef0 },
        Action::TradingCity => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x137d8c0 },
        Action::AddClientState(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1388590 },
        Action::CreateClientState => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1388730 },
        Action::Recruit(..) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xe23bb0 },
        Action::CancelQueued(..) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xe21e60 },
        Action::Company(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137ac60 },
        Action::JoinCompany => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13ceb20 },
        Action::LeaveCompany => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13ceb20 },
        Action::Empire(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137aa10 },
        Action::Seat(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137c9c0 },
        Action::Expand => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x1374d10 },
        Action::Reduce => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x1375170 },
        Action::Metropolitan => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x1343850 },
        Action::RaiseBanners => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13444b0 },
        Action::RaiseCawa => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1344910 },
        Action::CreateJanissaries => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1344d70 },
        Action::HolyOrder(_) => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x11583e0 },
        Action::Invest(_) => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x1343c50 },
        Action::Centralize => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x1342ee0 },
        Action::Concentrate => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x13433b0 },
        Action::Pasha(_) => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x1344100 },
        Action::CancelUnit(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13784a0 },
        Action::StopCore(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13786a0 },
        Action::StopConversion(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13789d0 },
        Action::Convert(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1389500 },
        Action::CultureOptions => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1376d80 },
        Action::CenterUpgrade(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137dd60 },
        Action::CenterDowngrade(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x137e260 },
        Action::Build(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1386e80 },
        Action::Destroy(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1379270 },
        Action::Cancel(..) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1379580 },
        Action::BuildProject(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x138c280 },
        Action::CancelProject { .. } => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x138c6e0 },
        Action::BoostProject { .. } => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x138cb10 },
        Action::Upgrade(..) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x138cfb0 },
        Action::Move(..) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x138d4c0 },
        Action::Enact(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13bbf20 },
    }
}

const fn units_action_policy(action: units::Action) -> ConfirmationPolicy {
    use units::Action;
    match action {
        Action::Reinforce(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1465c80 },
        Action::RecruitmentBusy => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1465c80 },
        Action::Pick(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x123e2a0 },
        Action::Area(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x123e2a0 },
        Action::Apply(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x123e2a0 },
        Action::Target(_, _) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x123e2a0 },
        Action::Retreat { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xe49f50 },
        Action::Transfer(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x146e8e0 },
        Action::TransferKind { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x146ec20 },
        Action::Template { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x14889a0 },
        Action::NewUnit => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1465190 },
        Action::Split => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1464fd0 },
        Action::ConformToTemplate => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1467820 },
        Action::Merge => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1464df0 },
        Action::Disband => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1464440 },
        Action::Consolidate { .. } => ConfirmationPolicy::Conditional { vanilla_rva: 0x1465520 },
        Action::Drill => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1467b80 },
        Action::March => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x14669d0 },
        Action::Embark => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x14657d0 },
        Action::Attach { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1481580 },
        Action::ChooseAttachment => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1465980 },
        Action::Detach => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1465b20 },
        Action::AutoTransport => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x14674a0 },
        Action::Mothball => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1467670 },
        Action::DetachSiege => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1465f20 },
        Action::DetachBlockade => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1466240 },
        Action::DetachDamaged => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x14663c0 },
        Action::Upgrade => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1467110 },
        Action::Stop(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1467d50 },
        Action::DetachSpecial => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x14660c0 },
        Action::DetachKind(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1465340 },
        Action::Seize => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x14666c0 },
        Action::Burn => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1466540 },
        Action::Attack => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1466840 },
        Action::Scorch => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1466b70 },
        Action::Raid => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1466eb0 },
        Action::HomeAtWar => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1467300 },
        Action::ForeignArmies => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1468080 },
        Action::Rebel => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1467ee0 },
        Action::Carpet => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1468220 },
        Action::LandExplore => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1467000 },
        Action::SupplyDepot => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x14683c0 },
        Action::RefillGarrison => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1468560 },
        Action::AllowAttach => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1466d10 },
        Action::GotoSiege => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1468700 },
        Action::DetachObsolete => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x14663c0 },
        Action::Next => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1464b10 },
        Action::Previous => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1464c80 },
        Action::Settings => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x123e2a0 },
        Action::Repair => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x123e2a0 },
        Action::Aggression => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x123e2a0 },
        Action::Adjust { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x123e2a0 },
        Action::FleetMenu => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x14679d0 },
        Action::Patrol => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x123e2a0 },
        Action::Evade => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1467300 },
        Action::Assign { .. } => ConfirmationPolicy::Conditional { vanilla_rva: 0x1482040 },
        Action::Recruit(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1482690 },
    }
}

const fn builders_area_change_policy(change: builders::areas::Change) -> ConfirmationPolicy {
    use builders::areas::Change;
    match change {
        Change::Make => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x1342320 },
        Change::Abandon => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13429d0 },
        Change::Centralize(_) => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x1342ee0 },
        Change::Concentrate => ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x13433b0 },
        Change::Edict(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x13bbf20 },
    }
}

const fn builders_improve_policy(order: builders::improve::Order) -> ConfirmationPolicy {
    use builders::improve::Order;
    match order {
        Order::Assign(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11ed6a0 },
        Order::Release(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11ed880 },
        Order::Recall(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11ed880 },
    }
}

fn builders_action_policy(action: &builders::Action) -> ConfirmationPolicy {
    use builders::Action;
    match action {
        Action::Area(change) => builders_area_change_policy(*change),
        Action::Estate(cmd) => governance_policy(cmd),
        Action::Train(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11c79f0 },
        Action::Save(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11d3570 },
        Action::DeleteTemplate(template) => {
            ConfirmationPolicy::Required { country_message: template.plan.fleet, vanilla_rva: if template.plan.fleet { 0x12124e0 } else { 0x121ed80 } }
        }
        Action::Automate(order) => builders_improve_policy(*order),
        Action::Develop(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11e7d90 },
        Action::Core => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x11d86d0 },
        Action::CancelCore => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x11d8a30 },
        Action::Exploit(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11fa7b0 },
        Action::Autonomy(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11da0d0 },
        Action::Missionary(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x11dc460 },
        Action::Culture(_) => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x11de930 },
        Action::CancelCulture => ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x11ded90 },
        Action::Build(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11d58c0 },
        Action::Manufactory(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11d58c0 },
        Action::Invest(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11f66f0 },
        Action::Hire(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1236920 },
        Action::Recruit { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11cf920 },
        Action::FlagshipPort => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x10f9180 },
        Action::Flagship(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x10fa5b0 },
        Action::SpecialLand { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11c1e10 },
        Action::SpecialNavy { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11c1e10 },
    }
}

fn dialogs_policy(cmd: &dialogs::Command) -> ConfirmationPolicy {
    use dialogs::Command;
    match cmd {
        Command::Customize(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xec6f10 },
        Command::Loan { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1185ea0 },
        Command::StopImproving { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1047890 },
        Command::RenameUnit(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1464180 },
        Command::Confirm(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1068750 },
        Command::Declare(_) => ConfirmationPolicy::Conditional { vanilla_rva: 0xedd370 },
        Command::RenameSubunit(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x146df70 },
        Command::Rename(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1373a80 },
        Command::Name(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xec7810 },
        Command::SuccessionWar { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x13e5d70 },
        Command::Answer { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0xefd3e0 },
        Command::Send(_) => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x12fb3c0 },
        Command::AssumeWarLeadership { .. } => ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x1490a30 },
    }
}

#[test]
fn every_command_and_outliner_order_carries_a_verified_confirmation_classification() {
    let tag = Tag(0x0100_0001_0041_5246);
    let province = ProvinceId::new(183).unwrap();
    let empty = GameText::empty();

    for order in [
        outliner::Order::CancelArmyRecruitment,
        outliner::Order::CancelNavyRecruitment,
        outliner::Order::RecallMissionary,
        outliner::Order::CancelBuilding,
        outliner::Order::RecallMerchant,
        outliner::Order::RecallDiplomat,
        outliner::Order::StopAutomation,
        outliner::Order::RecallColonist,
        outliner::Order::CancelCulture,
        outliner::Order::CancelCore,
    ] {
        let key = outliner::OutlinerRowKey { category: outliner::OutlinerCategory::Provinces, target: outliner::Target::Province(province) };
        let cmd = OrderedCommand::Outliner { actor: tag, key, order };
        assert_ne!(ordered_command_policy(&cmd).vanilla_rva(), 0, "{order:?} must cite a vanilla RVA");
    }

    for order in [governance::AdvisorOrder::Hire(1), governance::AdvisorOrder::Dismiss(1), governance::AdvisorOrder::Fire, governance::AdvisorOrder::Promote] {
        let cmd = DomainCommand::Governance(governance::Command::Advisor { seat: 0, occupant: None, order });
        assert_eq!(
            domain_command_policy(&cmd),
            ConfirmationPolicy::Required { country_message: false, vanilla_rva: advisor_order_policy(order).vanilla_rva() }
        );
    }

    for action in [
        mechanics::Action::ResetDebate,
        mechanics::Action::GoldenEra,
        mechanics::Action::JoinEmpire,
        mechanics::Action::LeaveEmpire,
        mechanics::Action::AddAll,
        mechanics::Action::Dismantle,
        mechanics::Action::OfficialLeague,
        mechanics::Action::HereticLeague,
        mechanics::Action::Invest,
        mechanics::Action::AppointCardinal,
        mechanics::Action::Council,
        mechanics::Action::Indulgence,
        mechanics::Action::ReformReligion,
    ] {
        assert_ne!(mechanics_action_policy(action).vanilla_rva(), 0);
    }

    // Army template deletion uses DefaultConfirm (0x121ed80), whereas fleet
    // template deletion uses CountryMessage (0x12124e0).
    let mut army_plan = builders::Composition::new(false);
    army_plan.counts[0] = 4;
    let army_template = builders::Template { name: GameText::from_bytes(b"Army").unwrap(), plan: army_plan };
    let army_delete = army_template.delete(tag).unwrap();
    assert_eq!(domain_command_policy(&DomainCommand::Builders(army_delete)), ConfirmationPolicy::Required { country_message: false, vanilla_rva: 0x121ed80 });

    let mut fleet_plan = builders::Composition::new(true);
    fleet_plan.counts[0] = 3;
    let fleet_template = builders::Template { name: GameText::from_bytes(b"Fleet").unwrap(), plan: fleet_plan };
    let fleet_delete = fleet_template.delete(tag).unwrap();
    assert_eq!(domain_command_policy(&DomainCommand::Builders(fleet_delete)), ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x12124e0 });

    // Province state-view investments prompt CountryMessage (0x1343c50), while
    // construction-window investments post immediately (0x11f66f0).
    assert_eq!(provinces_action_policy(provinces::Action::Invest(2)), ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x1343c50 });
    assert_eq!(builders_action_policy(&builders::Action::Invest(2)), ConfirmationPolicy::ImmediateInVanilla { vanilla_rva: 0x11f66f0 });
    assert_eq!(provinces_action_policy(provinces::Action::AbandonColony), ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0xe39b40 });
    assert_eq!(provinces_action_policy(provinces::Action::Policy(0)), ConfirmationPolicy::Required { country_message: true, vanilla_rva: 0x13cba10 });

    // ConfirmPrompt dialog variants preserve DefaultConfirm vs CountryMessage.
    let default_prompt = ConfirmPrompt::new(empty.clone(), empty.clone());
    assert_eq!(default_prompt.dialog, ConfirmDialog::DefaultConfirm);
    assert!(!default_prompt.is_country_message());
    let country_prompt = ConfirmPrompt::country_message(empty.clone(), empty);
    assert_eq!(country_prompt.dialog, ConfirmDialog::CountryMessage);
    assert!(country_prompt.is_country_message());
}

#[test]
fn outliner_cancellation_orders_require_confirmation_and_exclude_minority_expulsion() {
    use outliner::{Order, OutlinerCategory::*, OutlinerRowKey, Target};
    let province = ProvinceId::new(183).unwrap();
    let owner = Tag(0x0100_0001_0041_5246);

    for (category, kind, expected) in [
        (ArmyRecruitments, 0x28c8, Order::CancelArmyRecruitment),
        (NavyRecruitments, 0x28c8, Order::CancelNavyRecruitment),
        (MissionaryConstructions, 0x28c9, Order::RecallMissionary),
        (CultureConstructions, 0x2dfe, Order::CancelCulture),
        (CoreConstructions, 0x2dfd, Order::CancelCore),
    ] {
        let key = OutlinerRowKey { category, target: Target::Construction { province, kind, start: 1, owner, building: None } };
        assert_eq!(key.order(), Some(expected));
        assert!(matches!(outliner_order_policy(expected), ConfirmationPolicy::Required { country_message: false, .. }));
    }

    for kind in [0x28c6, 0x38a2] {
        let key = OutlinerRowKey { category: ColonistsEnroute, target: Target::Colonist { province, id: Some(1), kind } };
        assert_eq!(key.order(), Some(Order::RecallColonist));
        assert!(matches!(outliner_order_policy(Order::RecallColonist), ConfirmationPolicy::Required { country_message: false, .. }));
    }

    let expulsion = OutlinerRowKey { category: ColonistsEnroute, target: Target::Colonist { province, id: Some(1), kind: 0x3915 } };
    assert_eq!(expulsion.order(), None);
}
