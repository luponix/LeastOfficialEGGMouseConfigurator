//! Endgame Gear XM2 8k v2 (wired). The official XM2 8k v2 Configuration Tool v1.01 (firmware 1.04)
//! decodes the same bytes as the OP1 8k v2 tool, so protocol and layout are the OP1 8k v2 ones.
//! Not tested on hardware.

use crate::model::*;
use crate::models::op1_8k_v2;

pub static MODEL: Model = Model {
    key: "xm2-8k-v2",
    name: "Endgame Gear XM2 8k v2",
    tested_firmware: &[],
    interfaces: &[Interface { product_id: 0x1980, link: Link::Wired }],
    protocol: op1_8k_v2::PROTOCOL,
    layout: op1_8k_v2::LAYOUT,
};
