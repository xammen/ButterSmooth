// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What is done in the control centre about VPNs, the shared connection, the radios and what is paired. What is shown changes at once;
//! what Windows says about it later counts.
use crate::app::App;
use crate::state::*;
use crate::views::topic;
use smooth_core::links::{Phase, Trouble};
use smooth_platform::links::{Cmd, Event, VPN_PAGE};
use smooth_platform::{devices, util};

impl App {
    pub fn reach(&mut self, a: Act) {
        let on_its_way = |on: bool| if on { Phase::Coming } else { Phase::Leaving };
        let ask = match a {
            Act::Device(id, on) => {
                for d in self.st.devices.iter_mut().filter(|d| d.id == id) {
                    (d.going, d.failed) = (Some(on), None);
                }
                let _ = self.to.devices.send(devices::Cmd::Link(id, on));
                None
            }
            Act::Vpn(name, on) => {
                for v in self.st.links.vpns.iter_mut().filter(|v| v.name == name) {
                    (v.phase, v.trouble) = (on_its_way(on), None);
                }
                Some(Cmd::Vpn(name, on))
            }
            Act::Share(on) => {
                if let Some(s) = &mut self.st.links.share {
                    (s.phase, s.trouble) = (on_its_way(on), None);
                }
                Some(Cmd::Share(on))
            }
            Act::ShareKey(true) => Some(Cmd::Key),
            Act::ShareKey(false) => {
                self.st.share_key = None;
                None
            }
            Act::Guests => Some(Cmd::Look),
            Act::Silent(on) => {
                if let Some(a) = &mut self.st.links.air {
                    (a.silent, a.refused) = (on, false);
                }
                Some(Cmd::Silent(on))
            }
            _ => None,
        };
        if let Some(c) = ask {
            let _ = self.to.links.send(c);
        }
        self.dirty |= topic::NET;
    }
    pub fn linked(&mut self, e: Event) {
        let at = |a: &App, q| a.panel() == Some(&What::Quick(q));
        match e {
            // Whoever has left meanwhile does not want it on the screen any more.
            Event::Key(k) => self.st.share_key = k.filter(|_| at(self, Quick::Hotspot)),
            Event::State(l) if self.st.links == l => return,
            Event::State(l) => {
                let was = std::mem::replace(&mut self.st.links, l);
                // The password is between Windows and whoever sits there. Its page asks, and only as long as somebody waits for it.
                let asks = |v: &smooth_core::links::Vpn| v.trouble == Some(Trouble::Ask) && !was.vpns.contains(v);
                if at(self, Quick::Vpn) && self.st.links.vpns.iter().any(asks) && !self.run.hands_off {
                    self.expect();
                    util::thread("open", || {
                        util::open(VPN_PAGE);
                    });
                }
            }
        }
        self.dirty |= topic::NET;
    }
    pub fn look_at_links(&self) {
        let _ = self.to.links.send(Cmd::Look);
    }
    /// The way back from the pages behind the network leads to where somebody came from.
    pub fn led_from(&mut self, to: &What) {
        if matches!(to, What::Quick(Quick::Vpn | Quick::Hotspot)) {
            self.st.quick_back = if self.panel() == Some(&What::Quick(Quick::Wifi)) { Quick::Wifi } else { Quick::Main };
        }
    }
}
