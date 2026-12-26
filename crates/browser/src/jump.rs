//! What a right click on Dust in the taskbar offers. Windows draws that list; Dust only says what is in it.

use windows::Win32::{
    Storage::EnhancedStorage::PKEY_Title,
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, StructuredStorage::PROPVARIANT},
    UI::Shell::{
        Common::{IObjectArray, IObjectCollection}, DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, PropertiesSystem::IPropertyStore, ShellLink,
    },
};
use windows::core::{HSTRING, Interface, Result};

/// Each line has its words, and what Dust is started with.
pub fn fill(tasks: &[(String, String)]) -> Result<()> {
    unsafe {
        let program = HSTRING::from(std::env::current_exe().map_err(|_| windows::core::Error::from_thread())?.as_os_str());
        let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        let mut room = 0;
        let _removed: IObjectArray = list.BeginList(&mut room)?;
        let lines: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
        for (words, arguments) in tasks {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&program)?;
            link.SetArguments(&HSTRING::from(arguments))?;
            link.SetIconLocation(&program, 0)?;
            let store: IPropertyStore = link.cast()?;
            store.SetValue(&PKEY_Title, &PROPVARIANT::from(words.as_str()))?;
            store.Commit()?;
            lines.AddObject(&link)?;
        }
        list.AddUserTasks(&lines.cast::<IObjectArray>()?)?;
        list.CommitList()
    }
}
