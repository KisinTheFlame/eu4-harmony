//! A signal can arrive before the first snapshot or while a host is being
//! retired. Published buttons are consumed at signal admission. Never let
//! the old listeners open world-backed dialogs after a missing admission.
use super::{replace_hook, Point};

macro_rules! listeners {
    ($(($hook:ident,$rva:literal,$bytes:literal,$name:literal)),+ $(,)?)=>{
        $(replace_hook! {
            $hook(_ctx) => {
                if !super::super::uses_ordered_inputs() {
                    return Replace::Original;
                }
                Replace::Return
            }
        })+
        pub(super) fn points()->Vec<Point>{
            vec![$(Point::replace_hook($rva,$bytes,$name,&$hook)),+]
        }
    };
}

listeners! {
    (DEBASE,0xec0d30,"48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 20","Open the currency dialog"),
    (TAKE,0xec0dd0,"48 89 5c 24 10 57 48 83 ec 20 48 8b d9 48 8b b9 b0 00 00 00","Open the bank loan dialog"),
    (ALL,0xec0e20,"48 89 5c 24 10 57 48 83 ec 20 48 8b d9 48 8b b9 b0 00 00 00","Open the repay all dialog"),
    (LOANS,0xec0ea0,"48 89 5c 24 18 55 56 57 41 54 41 55 41 56","Populate the loan list"),
    (BANKRUPTCY,0xec1880,"48 89 5c 24 10 57 48 83 ec 20 48 8b d9 48 8b b9 b0 00 00 00","Open the bankruptcy dialog"),
    (INFLATION,0xec18d0,"48 89 5c 24 10 57 48 83 ec 60 48 8b f9 48 8b 15 94 e5 47 01","Reduce inflation from the economy page"),
    (INSTITUTIONS,0x1018150,"48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18","Toggle the institutions window"),
    (ORIGIN,0x1016280,"48 89 5c 24 08 57 48 83 ec 20 48 8b 81 b0 00 00 00","Look up the institution origin"),
    (EMBRACE,0x1016310,"48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 20","Open the institution dialog"),
    (SELECT,0x1018c80,"40 53 48 83 ec 20 48 8b 91 40 01 00 00 48 8b d9","Select an institution from a native row"),
}
