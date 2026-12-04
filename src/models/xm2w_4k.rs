//! Endgame Gear XM2w 4k, through the 4k dongle or the USB cable. The official XM2w 4k
//! Configuration Tool v1.04 (firmware 1.10) is the OP1w 4k tool with another cable product ID,
//! so protocol and layout are the OP1w 4k ones. Not tested on hardware.

use crate::model::*;
use crate::models::op1w_4k;

pub static MODEL: Model = Model {
    key: "xm2w-4k",
    name: "Endgame Gear XM2w 4k",
    tested_firmware: &[],
    interfaces: &[
        Interface { product_id: 0x1968, link: Link::Wired },
        Interface { product_id: 0x1970, link: Link::Dongle },
    ],
    protocol: op1w_4k::PROTOCOL,
    layout: op1w_4k::LAYOUT,
};
