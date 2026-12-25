//! The machine's switches for the quick settings: the radios, the wireless
//! networks, the screen's light, where sound comes out, dark mode. They are
//! read and set on a thread that is there only while the panel is open.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use hdx_core::panel::{Net, Output, Switches, tidy};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, LPARAM, WIN32_ERROR, WPARAM};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{DEVICE_STATE_ACTIVE, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eCommunications, eConsole, eMultimedia, eRender};
use windows::Win32::NetworkManagement::WiFi::{
    WLAN_AVAILABLE_NETWORK_CONNECTED, WLAN_AVAILABLE_NETWORK_LIST, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanConnect, WlanDisconnect,
    WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList, WlanOpenHandle, WlanScan, dot11_BSS_type_any, wlan_connection_mode_profile,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, CoTaskMemFree, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, STGM_READ,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegGetValueW, RegSetKeyValueW};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WbemLocator};
use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SendNotifyMessageW, WM_SETTINGCHANGE};
use windows::core::{BSTR, GUID, HSTRING, PCWSTR, Result, w};

use crate::{News, Post, log, spawn};

#[derive(Clone, Debug, PartialEq)]
pub enum Set {
    Wifi(bool),
    Bluetooth(bool),
    /// By the profile Windows keeps.
    Connect(String),
    Disconnect,
    /// 0 to 1.
    Light(f32),
    Output(String),
    Dark(bool),
    Microphone,
}

/// Reads and sets until it is dropped.
pub struct Panel(Sender<Set>);

const LOOK: Duration = Duration::from_secs(3);

impl Panel {
    pub fn start(post: Post) -> Self {
        let (tx, asked) = channel();
        spawn("switches", move || work(&post, &asked));
        Self(tx)
    }

    pub fn set(&self, s: Set) {
        let _ = self.0.send(s);
    }
}

fn work(post: &Post, asked: &Receiver<Set>) {
    let light = Light::new().inspect_err(|e| log::write(&format!("brightness: {e}"))).ok();
    let wlan = Wlan::new();
    if let Some(w) = &wlan {
        w.scan();
    }
    let (mut last, mut wait) = (None, LOOK);
    loop {
        let now = read(light.as_ref(), wlan.as_ref());
        if last.as_ref() != Some(&now) {
            last = Some(now.clone());
            post.send(News::Switches(now));
        }
        let first = match asked.recv_timeout(wait) {
            Ok(s) => s,
            Err(RecvTimeoutError::Timeout) => {
                wait = LOOK;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // Of a line that is dragged only where it is now counts.
        let mut all = vec![first];
        while let Ok(s) = asked.recv_timeout(Duration::from_millis(15)) {
            if matches!((&s, all.last()), (Set::Light(_), Some(Set::Light(_)))) {
                all.pop();
            }
            all.push(s);
        }
        for s in all {
            if let Err(e) = set(&s, light.as_ref(), wlan.as_ref()) {
                // Not by name: networks are the user's own business.
                let what = match s {
                    Set::Connect(_) => "Connect".into(),
                    Set::Output(_) => "Output".into(),
                    s => format!("{s:?}"),
                };
                log::write(&format!("switches: {what}: {e}"));
            }
        }
        // Said again even if nothing came of it: the panel has shown it as
        // done already.
        last = None;
        wait = Duration::from_millis(700);
    }
}

fn read(light: Option<&Light>, wlan: Option<&Wlan>) -> Switches {
    let on = |kind| radio(kind).and_then(|r| r.State().ok()).map(|s| s == RadioState::On);
    Switches {
        wifi: on(RadioKind::WiFi),
        bluetooth: on(RadioKind::Bluetooth),
        net: NetworkInformation::GetInternetConnectionProfile().and_then(|p| p.ProfileName()).map(|n| n.to_string_lossy()).unwrap_or_default(),
        nets: wlan.and_then(Wlan::nets),
        outputs: outputs().unwrap_or_default(),
        light: light.and_then(Light::now),
        dark: dark(),
        hears: hears(),
    }
}

fn set(s: &Set, light: Option<&Light>, wlan: Option<&Wlan>) -> Result<()> {
    let switch = |kind, on| -> Result<()> {
        // Desktop programs are asked nothing here; Windows wants it said.
        Radio::RequestAccessAsync()?.join()?;
        let Some(r) = radio(kind) else { return Ok(()) };
        let how = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join()?;
        log::write(&format!("switches: {kind:?} {how:?}"));
        Ok(())
    };
    match s {
        Set::Wifi(on) => {
            switch(RadioKind::WiFi, *on)?;
            if let Some(w) = wlan.filter(|_| *on) {
                w.scan();
            }
            Ok(())
        }
        Set::Bluetooth(on) => switch(RadioKind::Bluetooth, *on),
        Set::Connect(profile) => wlan.map_or(Ok(()), |w| w.connect(profile)),
        Set::Disconnect => wlan.map_or(Ok(()), Wlan::disconnect),
        Set::Light(v) => light.map_or(Ok(()), |l| l.set(*v)),
        Set::Output(id) => use_output(id),
        Set::Dark(on) => set_dark(*on),
        Set::Microphone => {
            crate::online::toggle_microphone();
            Ok(())
        }
    }
}

fn radio(kind: RadioKind) -> Option<Radio> {
    Radio::GetRadiosAsync().ok()?.join().ok()?.into_iter().find(|r| r.Kind() == Ok(kind))
}

// ---- Wireless networks ----------------------------------------------------

struct Wlan {
    handle: HANDLE,
    card: GUID,
}

fn wlan(code: u32) -> Result<()> {
    if code == ERROR_SUCCESS.0 { Ok(()) } else { Err(WIN32_ERROR(code).to_hresult().into()) }
}

fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

impl Wlan {
    /// The first wireless card.
    fn new() -> Option<Self> {
        let (mut version, mut handle) = (0, HANDLE::default());
        // SAFETY: the out pointers are to locals; the list is as long as it
        // says and freed here, the handle in `drop`.
        unsafe {
            wlan(WlanOpenHandle(2, None, &mut version, &mut handle)).ok()?;
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            let mut card = None;
            if wlan(WlanEnumInterfaces(handle, None, &mut list)).is_ok() && !list.is_null() {
                if (*list).dwNumberOfItems > 0 {
                    card = Some((*list).InterfaceInfo[0].InterfaceGuid);
                }
                WlanFreeMemory(list.cast());
            }
            let w = Self { handle, card: card.unwrap_or_default() };
            card.is_some().then_some(w)
        }
    }

    fn scan(&self) {
        // SAFETY: our handle and the card it gave.
        let _ = unsafe { WlanScan(self.handle, &self.card, None, None, None) };
    }

    /// `None` where Windows keeps them to itself, as without the permission
    /// to know the place.
    fn nets(&self) -> Option<Vec<Net>> {
        let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        // SAFETY: as in `new`; the array goes on for as many as are said.
        unsafe {
            wlan(WlanGetAvailableNetworkList(self.handle, &self.card, 0, None, &mut list)).ok()?;
            let all = std::slice::from_raw_parts((&raw const (*list).Network).cast(), (*list).dwNumberOfItems as usize);
            let nets = all
                .iter()
                .map(|n: &windows::Win32::NetworkManagement::WiFi::WLAN_AVAILABLE_NETWORK| {
                    let id = &n.dot11Ssid;
                    Net {
                        name: String::from_utf8_lossy(&id.ucSSID[..(id.uSSIDLength as usize).min(32)]).into_owned(),
                        profile: text(&n.strProfileName),
                        bars: n.wlanSignalQuality.div_ceil(25).min(4) as u8,
                        locked: n.bSecurityEnabled.as_bool(),
                        on: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    }
                })
                .collect();
            WlanFreeMemory(list.cast());
            Some(tidy(nets))
        }
    }

    fn connect(&self, profile: &str) -> Result<()> {
        let name = HSTRING::from(profile);
        let p = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(name.as_ptr()),
            dot11BssType: dot11_BSS_type_any,
            ..Default::default()
        };
        // SAFETY: `p` and the name in it outlive the call.
        wlan(unsafe { WlanConnect(self.handle, &self.card, &p, None) })
    }

    fn disconnect(&self) -> Result<()> {
        // SAFETY: as in `scan`.
        wlan(unsafe { WlanDisconnect(self.handle, &self.card, None) })
    }
}

impl Drop for Wlan {
    fn drop(&mut self) {
        // SAFETY: opened in `new`, closed once.
        unsafe { WlanCloseHandle(self.handle, None) };
    }
}

// ---- The screen's light ---------------------------------------------------

/// The built-in screen's; others have no such switch in Windows.
struct Light {
    wmi: IWbemServices,
    /// The screen, as Windows names it for this.
    at: BSTR,
}

fn get(o: &IWbemClassObject, name: PCWSTR) -> Result<VARIANT> {
    let mut v = VARIANT::default();
    // SAFETY: the out pointer is to a local.
    unsafe { o.Get(name, 0, &mut v, None, None)? };
    Ok(v)
}

impl Light {
    fn new() -> Result<Self> {
        // SAFETY: plain COM calls on a thread ready for COM.
        unsafe {
            let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let none = BSTR::new();
            let wmi = l.ConnectServer(&BSTR::from("root\\WMI"), &none, &none, &none, 0, &none, None)?;
            CoSetProxyBlanket(&wmi, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
            let mut me = Self { wmi, at: BSTR::new() };
            let first = me.first("SELECT * FROM WmiMonitorBrightnessMethods")?;
            me.at = BSTR::try_from(&get(&first, w!("__PATH"))?)?;
            Ok(me)
        }
    }

    fn first(&self, query: &str) -> Result<IWbemClassObject> {
        // SAFETY: plain COM calls; the array and the count are locals.
        unsafe {
            let all = self.wmi.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
            let (mut one, mut n) = ([None], 0);
            all.Next(2_000, &mut one, &mut n).ok()?;
            let [first] = one;
            first.ok_or_else(|| windows::Win32::Foundation::E_NOTIMPL.into())
        }
    }

    fn now(&self) -> Option<f32> {
        let o = self.first("SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active = TRUE").ok()?;
        let v = i32::try_from(&get(&o, w!("CurrentBrightness")).ok()?).ok()?;
        Some((v as f32 / 100.0).clamp(0.0, 1.0))
    }

    fn set(&self, v: f32) -> Result<()> {
        // SAFETY: plain COM calls; every out pointer is to a local.
        unsafe {
            let (mut class, mut asks) = (None, None);
            self.wmi.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), Default::default(), None, Some(&mut class), None)?;
            let class: IWbemClassObject = class.ok_or(windows::Win32::Foundation::E_NOTIMPL)?;
            class.GetMethod(w!("WmiSetBrightness"), 0, &mut asks, std::ptr::null_mut())?;
            let say = asks.ok_or(windows::Win32::Foundation::E_NOTIMPL)?.SpawnInstance(0)?;
            say.Put(w!("Timeout"), 0, &VARIANT::from(1_i32), 0)?;
            say.Put(w!("Brightness"), 0, &VARIANT::from((v.clamp(0.0, 1.0) * 100.0).round() as i32), 0)?;
            self.wmi.ExecMethod(&self.at, &BSTR::from("WmiSetBrightness"), Default::default(), None, &say, None, None)
        }
    }
}

// ---- Sound ----------------------------------------------------------------

mod policy {
    #![allow(non_snake_case)]
    use windows::Win32::Media::Audio::ERole;
    use windows::core::{HRESULT, IUnknown, PCWSTR, interface};

    /// What Windows' own sound settings switch the speakers with. It isn't
    /// written down anywhere, but has been the same since Windows 7.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn mix_format(&self) -> HRESULT;
        fn device_format(&self) -> HRESULT;
        fn reset_format(&self) -> HRESULT;
        fn set_format(&self) -> HRESULT;
        fn period(&self) -> HRESULT;
        fn set_period(&self) -> HRESULT;
        fn share_mode(&self) -> HRESULT;
        fn set_share_mode(&self) -> HRESULT;
        fn property(&self) -> HRESULT;
        fn set_property(&self) -> HRESULT;
        pub fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    }
}

const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

fn outputs() -> Result<Vec<Output>> {
    // SAFETY: plain COM calls; the ids are freed once they are copied.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let id_of = |d: &windows::Win32::Media::Audio::IMMDevice| -> Result<String> {
            let p = d.GetId()?;
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0.cast()));
            Ok(s)
        };
        let now = all.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| id_of(&d)).unwrap_or_default();
        let list = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            let d = list.Item(i)?;
            let id = id_of(&d)?;
            let name = d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default();
            out.push(Output { on: id == now, id, name });
        }
        Ok(out)
    }
}

fn use_output(id: &str) -> Result<()> {
    let id = HSTRING::from(id);
    // SAFETY: the interface is as declared above; the id outlives the calls.
    unsafe {
        let p: policy::IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        for role in [eConsole, eMultimedia, eCommunications] {
            p.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok()?;
        }
    }
    Ok(())
}

fn hears() -> Option<bool> {
    // SAFETY: plain COM calls.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let v: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?.Activate(CLSCTX_ALL, None).ok()?;
        Some(!v.GetMute().ok()?.as_bool())
    }
}

// ---- Dark mode ------------------------------------------------------------

const LOOKS: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

fn dark() -> bool {
    let (mut v, mut n) = (1_u32, 4_u32);
    // SAFETY: a number of four bytes goes where there is room for it.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, LOOKS, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) };
    r.is_ok() && v == 0
}

/// As Windows' settings do: for programs and for Windows itself.
fn set_dark(on: bool) -> Result<()> {
    let light = u32::from(!on);
    // SAFETY: `light` is four bytes long; the word told outlives the call as
    // it is static.
    unsafe {
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            RegSetKeyValueW(HKEY_CURRENT_USER, LOOKS, name, REG_DWORD.0, Some((&raw const light).cast()), 4).ok()?;
        }
        SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").0 as isize))
    }
}
