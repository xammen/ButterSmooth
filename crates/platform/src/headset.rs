//! Connecting paired Bluetooth devices and letting them go. Windows has no call that connects just any of them: its own list asks
//! the driver of the sound to do it, and so does this. Of the others a classic link can be cut, and they begin the next one themselves.
//!
//! After fursonek/smooth#877, by Михаил Новиков (4upokabra), and #1500, by shaurya (agnsha).
use crate::util::take;
use std::collections::{HashMap, HashSet};
use windows::core::*;
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Devices::Properties::DEVPKEY_Device_ContainerId;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToGUID;
use windows::Win32::System::Com::*;
use windows::Win32::System::IO::DeviceIoControl;

/// Of `bthioctl.h`, which the `windows` crate leaves out.
const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x41_000C;

/// The device it is part of, whether it can be heard now, and itself.
type End = (u128, bool, IMMDevice);
/// All outputs and microphones, also those of devices that are away, by the device they are part of. That number is the same
/// everywhere in Windows, and a name is not. One that somebody disabled says nothing about its device.
fn ends() -> Result<(IMMDeviceEnumerator, Vec<End>)> {
    const OF: PROPERTYKEY = PROPERTYKEY { fmtid: DEVPKEY_Device_ContainerId.fmtid, pid: DEVPKEY_Device_ContainerId.pid };
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = e.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0))?;
        let one = |d: IMMDevice| -> Result<_> {
            let of = PropVariantToGUID(&d.OpenPropertyStore(STGM_READ)?.GetValue(&OF)?)?;
            Ok((of.to_u128(), d.GetState()? == DEVICE_STATE_ACTIVE, d))
        };
        // One that does not answer must not hide the others.
        let list = (0..all.GetCount()?).filter_map(|i| one(all.Item(i).ok()?).ok()).collect();
        Ok((e, list))
    }
}
/// The devices with sound, and whether it is there right now.
pub fn sounds() -> HashMap<u128, bool> {
    let mut out = HashMap::new();
    for (of, open, _) in ends().map_or(vec![], |e| e.1) {
        *out.entry(of).or_insert(false) |= open;
    }
    out
}

/// Ask a device to connect or to let go. `false`: nobody took the request. `true` only means that it is being tried; `sounds` tells
/// whether it has worked. This can take seconds.
pub fn ask(device: u128, on: bool) -> bool {
    if crate::util::guest() {
        return false;
    }
    let id = if on { KSPROPERTY_ONESHOT_RECONNECT } else { KSPROPERTY_ONESHOT_DISCONNECT };
    let p = KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: KSPROPSETID_BtAudio, Id: id.0 as u32, Flags: KSPROPERTY_TYPE_GET } } };
    let Ok((all, list)) = ends() else { return false };
    let (mut asked, mut taken) = (HashSet::new(), false);
    for (_, _, d) in list.iter().filter(|e| e.0 == device) {
        // An end has a single connector, and its driver is at the other side of it. Music and calls have one each, and both have
        // to be asked; the output and the microphone for calls share theirs.
        let driver = || unsafe { d.Activate::<IDeviceTopology>(CLSCTX_ALL, None)?.GetConnector(0)?.GetDeviceIdConnectedTo().map(take) };
        let Ok(id) = driver() else { continue };
        if !asked.insert(id.clone()) {
            continue;
        }
        let send = || unsafe {
            let k: IKsControl = all.GetDevice(&HSTRING::from(&id))?.Activate(CLSCTX_ALL, None)?;
            k.KsProperty(&p, size_of_val(&p) as u32, std::ptr::null_mut(), 0, &mut 0)
        };
        taken |= send().is_ok();
    }
    taken
}

/// Cut a classic link at whichever radio has it. The device stays paired.
pub fn cut(address: u64) -> bool {
    if crate::util::guest() {
        return false;
    }
    unsafe {
        let mut radio = HANDLE::default();
        let p = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let Ok(find) = BluetoothFindFirstRadio(&p, &mut radio) else { return false };
        let mut done = false;
        loop {
            done |= DeviceIoControl(radio, IOCTL_BTH_DISCONNECT_DEVICE, Some((&raw const address).cast()), size_of::<u64>() as u32, None, 0, Some(&mut 0), None).is_ok();
            let _ = CloseHandle(radio);
            if done || BluetoothFindNextRadio(find, &mut radio).is_err() {
                break;
            }
        }
        let _ = BluetoothFindRadioClose(find);
        done
    }
}
