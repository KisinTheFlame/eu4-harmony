use crate::alerts::TradeNodeId;
use crate::{provinces::Action, GameText, ProvinceId, Tag, Tip};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomingNode {
    pub name: GameText,
    pub tip: Tip,
    pub node: TradeNodeId,
    pub location: Option<ProvinceId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerModifier {
    pub country: Tag,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvoyOption {
    pub action: Action,
    pub caption: GameText,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MerchantChoice {
    pub action: Action,
    pub caption: GameText,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TradePolicy {
    pub index: i32,
    pub sprite: GameText,
    pub active: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TradeDetails {
    pub incoming: Vec<IncomingNode>,
    pub outgoing: Vec<IncomingNode>,
    pub modifiers: Vec<PowerModifier>,
    pub pirates: Option<Tag>,
    pub merchant_status: GameText,
    pub picking_label: GameText,
    pub show_cancel_button: bool,
    pub envoy_actions: Vec<EnvoyOption>,
    pub collect_merchants: Vec<MerchantChoice>,
    pub transfer_merchants: Vec<MerchantChoice>,
    pub policies: Vec<TradePolicy>,
}

impl TradeDetails {
    pub fn bytes(&self) -> usize {
        self.incoming.capacity() * size_of::<IncomingNode>()
            + self.incoming.iter().map(|r| r.name.byte_len() + r.tip.bytes()).sum::<usize>()
            + self.outgoing.capacity() * size_of::<IncomingNode>()
            + self.outgoing.iter().map(|r| r.name.byte_len() + r.tip.bytes()).sum::<usize>()
            + self.modifiers.capacity() * size_of::<PowerModifier>()
            + self.modifiers.iter().map(|r| r.tip.bytes()).sum::<usize>()
            + self.merchant_status.byte_len()
            + self.picking_label.byte_len()
            + self.envoy_actions.capacity() * size_of::<EnvoyOption>()
            + self.envoy_actions.iter().map(|r| r.caption.byte_len()).sum::<usize>()
            + self.collect_merchants.capacity() * size_of::<MerchantChoice>()
            + self.collect_merchants.iter().map(|r| r.caption.byte_len()).sum::<usize>()
            + self.transfer_merchants.capacity() * size_of::<MerchantChoice>()
            + self.transfer_merchants.iter().map(|r| r.caption.byte_len()).sum::<usize>()
            + self.policies.capacity() * size_of::<TradePolicy>()
            + self.policies.iter().map(|r| r.sprite.byte_len()).sum::<usize>()
    }
}
