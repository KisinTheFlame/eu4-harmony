//! Capabilities take only a country for some actions that need a picker in the panel.
#[macro_export]
macro_rules! foreign_actions {
    ($emit:ident,$d:tt) => {
        $crate::foreign_actions! { @emit $emit, $d;
            picker {
                StealMaps 0x33c8 1 "steal_maps" 0x21d4978 "stealmap" (Steal);
                SellShips 0x3028 1 "sell_ships" 0x21b12c0 "sell_ships_action" (Ships);
                ShareMaps 0x3323 1 "share_maps" 0x21d3f50 "sharemap" (Share);
            }
            custom {
                OfferPeace 0x293c 1 "offer_peace" 0x2094090 "requestpeace";
                DeclareWar 0x293b 1 "declare_war" 0x2093e88 "declarewar";
                ProposeAlliance 0x293d 1 "propose_alliance" 0x2094298 "allianceaction";
                CallToArms 0x294d 1 "call_to_arms" 0x2096520 "callaction";
            }
            detailed {
                EnforcePeace 0x2dda 1 "enforce_peace" 0x2182740 "enforce_peace" (enemy);
                DemandUnlawfulTerritory 0x2e0b 1 "demand_unlawful_territory" 0x21888c0 "demand_unlawful_territory_action" (province);
                TradeFavorsForTrust 0x3bd3 1 "trade_favors_for_trust" 0x22c60e8 "trade_favors_for_trust" (favors, trust);
                FabricateClaim 0x2af1 1 "fabricate_claim" 0x20cb018 "fabricate_claim" (province);
                ClaimStates 0x36b6 1 "claim_states" 0x20f9990 "claim_states" (province);
                SupportRebels 0x2dde 1 "support_rebels" 0x2182f60 "support_rebels" (rebels);
                TransferTradePower 0x2e09 1 "transfer_trade_power" 0x21886b8 "transfer_trade_power" (percent);
                ThreatenWar 0x3307 1 "threaten_war" 0x21d0670 "threaten_war" (province);
                SendGift 0x2948 1 "send_gift" 0x20958f0 "giftaction" (amount);
                InterveneInWar 0x343e 1 "intervene_in_war" 0x2209880 "intervene_in_war" (enemy);
                BreakAlliance 0x3375 1 "break_alliance" 0x21fc748 "break_alliance" (ally);
                TradeFavorsToBreakAlliance 0x3bcb 1 "trade_favors_to_break_alliance" 0x22c50a8 "break_alliance_favor" (ally);
                TradeFavorsToReduceRelations 0x3bcd 1 "trade_favors_to_reduce_relations" 0x22c54b8 "reduce_relations_favor" (target);
                OfferLoan 0x2a24 1 "offer_loan" 0x20b15c8 "offerloan" (amount);
                SubsidizeWar 0x2a25 1 "subsidize_war" 0x20b17d0 "warsubsidy" (amount, duration);
                SellProvince 0x2a29 1 "sell_province" 0x20b1ff0 "sellprov" (province, price);
                TradeFavorsForCore 0x3bcc 1 "trade_favors_for_core" 0x22c52b0 "return_core_favor" (province);
                OfferCondottieri 0x33b9 1 "offer_condottieri" 0x2201680 "condottieri_action" (army, price);
                CharterCompany 0x3866 1 "charter_company" 0x225f5a0 "charter_company" (province, price);
                AppointCardinal 0x39c1 1 "appoint_cardinal" 0x22885b8 "appoint_cardinal" (pay);
            }
            simple {
                SurrenderUnconditionally 0x33c4 1 "surrender_unconditionally" 0x21d4158 "unconditional_surrender";
                CancelAlliance 0x293d 0 "cancel_alliance" 0x2094298 "allianceaction";
                SupportIndependence 0x2f2e 1 "support_independence" 0x21a47a0 "support_independence_action";
                StopSupportingIndependence 0x2f2e 0 "stop_supporting_independence" 0x21a47a0 "support_independence_action";
                FormCoalition 0x2de0 1 "form_coalition" 0x2183370 "form_coalition";
                LeaveCoalition 0x2de0 0 "leave_coalition" 0x2183370 "form_coalition";
                DemandReligiousUnity 0x2d48 1 "demand_religious_unity" 0x21700b8 "religious_unity_action";
                RemoveElector 0x3177 1 "remove_elector" 0x21c8e98 "remove_electorate";
                GrantElector 0x2b1c 1 "grant_elector" 0x20d0568 "grant_electorate";
                RemoveFreeCity 0x31f7 1 "remove_free_city" 0x21e69e8 "remove_freecity";
                GrantFreeCity 0x31f6 1 "grant_free_city" 0x21e67e0 "grant_freecity";
                CallCrusade 0x2cd5 1 "call_crusade" 0x2161720 "call_crusade_action";
                Excommunicate 0x2cd6 1 "excommunicate" 0x2161928 "excommunicate_action";
                LiftExcommunication 0x2cd6 0 "lift_excommunication" 0x2161928 "excommunicate_action";
                InviteToFederation 0x2f0f 1 "invite_to_federation" 0x21a2f40 "invite_to_federation";
                RemoveFromFederation 0x2f0f 0 "remove_from_federation" 0x21a2f40 "invite_to_federation";
                AskToJoinFederation 0x2f0e 1 "ask_to_join_federation" 0x21a2d38 "request_to_join_federation";
                LeaveFederation 0x2f0e 0 "leave_federation" 0x21a2d38 "request_to_join_federation";
                InviteToTradeLeague 0x331d 1 "invite_to_trade_league" 0x21d3320 "invite_to_trade_league";
                RemoveFromTradeLeague 0x331d 0 "remove_from_trade_league" 0x21d3320 "invite_to_trade_league";
                InviteToEmpire 0x3b85 1 "invite_to_empire" 0x22bc480 "invite_to_hre";
                AskToJoinTradeLeague 0x3320 1 "ask_to_join_trade_league" 0x21d3938 "request_to_join_trade_league";
                ImproveRelations 0x2ddb 1 "improve_relations" 0x2182948 "improve_relation";
                StopImprovingRelations 0x2ddb 0 "stop_improving_relations" 0x2182948 "improve_relation";
                Annex 0x293f 1 "annex" 0x20946a8 "annexationaction";
                CancelAnnexation 0x293f 0 "cancel_annexation" 0x20946a8 "annexationaction";
                Integrate 0x2a9c 1 "integrate" 0x20c0780 "integrationaction";
                CancelIntegration 0x2a9c 0 "cancel_integration" 0x20c0780 "integrationaction";
                DesignateMarch 0x301d 1 "designate_march" 0x21b0488 "designate_march";
                RevokeMarch 0x301d 0 "revoke_march" 0x21b0488 "designate_march";
                AbandonUnion 0x34af 1 "abandon_union" 0x220f5f0 "abandon_union";
                OfferVassalization 0x2940 1 "offer_vassalization" 0x20948b0 "vassalaction";
                ReleaseVassal 0x2940 0 "release_vassal" 0x20948b0 "vassalaction";
                AskForMarch 0x3021 1 "ask_for_march" 0x21b0898 "ask_for_march";
                DemandTributary 0x35bd 1 "demand_tributary" 0x2220418 "tributary_state_action";
                ReleaseTributary 0x35bd 0 "release_tributary" 0x2220418 "tributary_state_action";
                ArrangeRoyalMarriage 0x28df 1 "arrange_royal_marriage" 0x20885b0 "royal_marriage";
                BreakRoyalMarriage 0x28df 0 "break_royal_marriage" 0x20885b0 "royal_marriage";
                ConvertTributaryToVassal 0x3c89 1 "convert_tributary_to_vassal" 0x22d99b8 "convert_tributary_to_vassal";
                TradeFavorsForGold 0x3bce 1 "trade_favors_for_gold" 0x22c56c0 "trade_favors_for_gold";
                TradeFavorsForMen 0x3bcf 1 "trade_favors_for_men" 0x22c58c8 "trade_favors_for_men";
                TradeFavorsForSailors 0x3bd0 1 "trade_favors_for_sailors" 0x22c5ad0 "trade_favors_for_sailors";
                TradeFavorsForHeir 0x3bd2 1 "trade_favors_for_heir" 0x22c5ee0 "trade_favors_for_heir";
                TradeFavorsForWarPreparations 0x3bd4 1 "trade_favors_for_war_preparations" 0x22c62f0 "trade_favors_for_war_prep";
                SupportHeir 0x2ff6 1 "support_heir" 0x20ddec0 "support_heir";
                StopSupportingHeir 0x2ff6 0 "stop_supporting_heir" 0x20ddec0 "support_heir";
                CurryFavors 0x3acc 1 "curry_favors" 0x22a6518 "curry_favors";
                StopCurryingFavors 0x3acc 0 "stop_currying_favors" 0x22a6518 "curry_favors";
                BuildSpyNetwork 0x3378 1 "build_spy_network" 0x21fcd60 "spy_network";
                StopBuildingSpyNetwork 0x3378 0 "stop_building_spy_network" 0x21fcd60 "spy_network";
                CounterEspionage 0x33f9 1 "counter_espionage" 0x2203f20 "counterespionage";
                StopCounterEspionage 0x33f9 0 "stop_counter_espionage" 0x2203f20 "counterespionage";
                JustifyTradeConflict 0x2f5e 1 "justify_trade_conflict" 0x21a6e38 "justify_trade_conflict";
                SlanderMerchants 0x337b 1 "slander_merchants" 0x21fd378 "slander_merchants";
                SabotageRecruitment 0x33bf 1 "sabotage_recruitment" 0x22022b0 "sabotage_recruitment";
                SowDiscontent 0x2ddf 1 "sow_discontent" 0x2183168 "sow_discontent";
                SabotageReputation 0x2ddd 1 "sabotage_reputation" 0x2182d58 "sabotage_reputation";
                CorruptOfficials 0x337c 1 "corrupt_officials" 0x21fd580 "corrupt_officials";
                InfiltrateAdministration 0x2ddc 1 "infiltrate_administration" 0x2182b50 "infiltrate_administration";
                AgitateForLiberty 0x3242 1 "agitate_for_liberty" 0x21ce5f0 "agitate_for_liberty";
                CancelTradePowerTransfer 0x2e09 0 "cancel_trade_power_transfer" 0x21886b8 "transfer_trade_power";
                SteerTrade 0x3778 1 "steer_trade" 0x2243ad0 "steer_trade";
                StopSteeringTrade 0x3778 0 "stop_steering_trade" 0x2243ad0 "steer_trade";
                Embargo 0x293e 1 "embargo" 0x20944a0 "embargoaction";
                LiftEmbargo 0x293e 0 "lift_embargo" 0x20944a0 "embargoaction";
                AskToBeTributary 0x35c4 1 "ask_to_be_tributary" 0x2221250 "ask_for_tributary_state_action";
                Guarantee 0x2941 1 "guarantee" 0x2094ab8 "guaranteeaction";
                CancelGuarantee 0x2941 0 "cancel_guarantee" 0x2094ab8 "guaranteeaction";
                Warn 0x2942 1 "warn" 0x2094cc0 "warningaction";
                AskMilitaryAccess 0x2943 1 "ask_military_access" 0x2094ec8 "milaccess";
                CancelMilitaryAccess 0x2943 0 "cancel_military_access" 0x2094ec8 "milaccess";
                OfferMilitaryAccess 0x2944 1 "offer_military_access" 0x20950d0 "offermilaccess";
                RevokeMilitaryAccess 0x2944 0 "revoke_military_access" 0x20950d0 "offermilaccess";
                AskFleetBasing 0x2dd6 1 "ask_fleet_basing" 0x2181f20 "fleet_access";
                CancelFleetBasing 0x2dd6 0 "cancel_fleet_basing" 0x2181f20 "fleet_access";
                OfferFleetBasing 0x2dd7 1 "offer_fleet_basing" 0x2182128 "offer_fleet_access";
                RevokeFleetBasing 0x2dd7 0 "revoke_fleet_basing" 0x2182128 "offer_fleet_access";
                ShareKnowledge 0x3776 1 "share_knowledge" 0x22436c0 "knowledge_sharing";
                StopSharingKnowledge 0x3776 0 "stop_sharing_knowledge" 0x22436c0 "knowledge_sharing";
                AskForKnowledgeSharing 0x3edc 1 "ask_for_knowledge_sharing" 0x2322398 "ask_knowledge_sharing";
                ImperialRelations 0x2d46 1 "imperial_relations" 0x216fca8 "imperial_relations_action";
                ImperialRealmWar 0x3a6b 1 "imperial_realm_war" 0x229d2d8 "imperial_realm_war_action";
                TakeOnDebt 0x3469 1 "take_on_debt" 0x21d7830 "takeondebt";
                Influence 0x346e 1 "influence" 0x21d8258 "influence_nation";
                Insult 0x2947 1 "insult" 0x20956e8 "insultaction";
                ClaimThrone 0x2949 1 "claim_throne" 0x2095af8 "claimaction";
                StopWarSubsidies 0x2a25 0 "stop_war_subsidies" 0x20b17d0 "warsubsidy";
                RecallCondottieri 0x33b9 0 "recall_condottieri" 0x2201680 "condottieri_action";
            }
        }
    };
    (@emit panel_actions, $d:tt; $($table:tt)*) => {
        panel_actions! { $d; $($table)* }
    };
    (@emit $emit:ident, $d:tt;
        picker {$( $id:ident $token:literal $offer:literal $name:literal $at:literal $key:literal ($form:ident); )*}
        custom $custom:tt detailed $details:tt simple { $($simple:tt)* }
    ) => {
        $emit! { $d; custom $custom detailed $details simple {
            $($simple)* $( $id $token $offer $name $at $key; )*
        } }
    };
}
pub const SCRIPTED: u32 = 0x3662;
pub const NO_ACCEPTANCE: [u32; 12] = [0x3028, 0x2a29, 0x3bcc, 0x2de0, 0x2dda, 0x293c, 0x3307, 0x33b9, 0x3375, 0x3bcb, 0x3bcd, 0x3866];

macro_rules! panel_actions {
    ($d:tt;
        picker {$( $id:ident $pt:literal $po:literal $pn:literal $pa:literal $pk:literal ($form:ident); )*}
        custom {$( $c:ident $ct:literal $co:literal $cn:literal $ca:literal $ck:literal; )*}
        detailed {$( $detailed:ident $dt:literal $offer:literal $dn:literal $da:literal $dk:literal ($($arg:ident),+); )*}
        simple {$( $s:ident $st:literal $so:literal $sn:literal $sa:literal $sk:literal; )*}
    ) => {
        pub(in crate::domain) fn picker(token: u32) -> Option<crate::domain::dialogs::outgoing::Form> {
            use crate::domain::dialogs::outgoing::Form;
            match token {
                $($pt => Some(Form::$form),)*
                _ => None,
            }
        }
        #[cfg(test)]
        pub(in crate::domain) const ALL:&[u32]=&[$($pt,)* $($ct,)* $($dt,)* $($st,)* SCRIPTED];
    };
}
foreign_actions!(panel_actions,$);
