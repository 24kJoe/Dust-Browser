# Bring data from another browser

For the current research on direct migration APIs and planned additions, see
[browser migration research](browser-migration-research.md).

Open **Settings > Other browsers**. Dust discovers local Chrome, Edge, Brave,
Vivaldi, Opera and Firefox-family profiles and keeps their source files unchanged.

| Data | How it moves |
| --- | --- |
| Bookmarks and their folders | Choose the profiles and use **Bring in**, or choose an exported bookmarks HTML file. |
| History | Choose **History**; up to 10,000 visits per source profile. |
| Open tabs and groups | Choose **Open tabs**. They become saved groups. Close the source browser if its tab files are busy. |
| Saved passwords | Export passwords as CSV in the source browser, then use **Import passwords** beside that profile in Dust. |
| Browser settings | **Browser settings** imports recognized theme, search engine, restore-on-startup, default zoom and bookmarks-bar choices. Existing non-default Dust choices are preserved. |
| Contact addresses | **Saved addresses** imports ordinary contact details into the destination profile's encrypted address book. |
| Extensions | **Extensions** copies supported Manifest V3 packages into the destination profile, ready for permission review before first use. |

The last three choices are selected by default, so they move with the selected
profiles when you press **Bring in**. Deselect a choice to leave that category out.
The source rows show the available counts; the result reports imported, duplicate
and skipped items, including unreadable address formats and incompatible packages.

Address readers support Chromium's current `address_type_tokens` table, earlier
`local_addresses_type_tokens` / `contact_info_type_tokens` and recognized legacy
`autofill_profiles` contact columns, plus Firefox's `autofill-profiles.json` address
records. Card and authentication fields are excluded. Sources with unsupported
address schemas are skipped. No attempt is made to decrypt a source browser vault.

To use imported contact details, enable **Remember form entries**. Suggestions are
available for recognized contact fields on an active, supported website. A field
is filled only after you select a suggestion; importing does not submit a form.
The remove button on an address suggestion removes that saved address from Dust.

Imported extension packages do not include extension account storage, native
helpers or source permission grants. Manifest V2, theme/app packages and packages
requiring native messaging are skipped. Review the copied extension in
**Extensions** and switch it on to accept its permissions. Engine compatibility
is checked when enabled; a copied Manifest V3 package is not a guarantee that all
of its browser-specific APIs are supported. No extensions are downloaded during
migration. Chromium packages are selected by numeric version, not folder-name
sorting; recognized Firefox WebExtension packages can be migrated too.

**Take out again** removes the addresses and unreviewed extension copies from that
batch, and restores imported settings only while they still equal the imported
values. Extensions you subsequently enabled are kept. Existing destination data
and settings changed after migration are preserved. Separate-profile imports
have their own receipts in their corresponding Dust profiles.

**A profile for each** puts the selected source's password export in its matching
Dust profile, creating that profile if needed. **All into this one** uses the current
Dust profile. The excluded websites apply to these password imports too. Existing
accounts are preserved; importing the same export again does not replace them.
Close a destination Dust profile before importing into it from another profile.

Password exports with `url`, `username` and `password` columns are supported,
including Chrome and Firefox CSV exports. Other supported column names are
`website` / `login_uri`, `user` / `login_username`, and `login_password`.
Only supported website logins are imported. No credentials are uploaded.
Dust protects imported passwords with the current Windows account. Delete the
exported CSV when finished: the export itself contains readable passwords.

This is not a complete copy of another browser. Cookies, signed-in sessions,
passkeys, payment cards and settings with no supported Dust equivalent remain
in the source browser. Custom homepage URLs, arbitrary search templates, browser
policies and source security/privacy settings are not applied. Firefox search
engine and default zoom are not currently mapped. Sign in to websites again
in Dust. Detection covers the configured browser families, not a promise that
every past or future version of each browser uses a supported data format.

Export instructions: [Chrome](https://support.google.com/chrome/answer/13068232),
[Firefox](https://support.mozilla.org/en-US/kb/export-login-data-firefox).
