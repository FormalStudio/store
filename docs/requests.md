# Store app page

- [x] Add a carousel to NativeDesktop and cover the empty button with a regression test.
- [x] Show the app, screenshots, available package facts, links, releases, permissions and related apps.
- [x] Explain failed availability checks without printing program output.
- [x] Show processor support alongside the selected package's other facts.
- [x] Name packages when the same source has more than one offer.
- [x] List the Store on every desktop and require polkit in the Arch package.
- [x] Check the app page in both colour schemes and on both architectures.
- [x] Verify drag cancellation, the last peek, keyboard focus, automatic paging and resizing in NativeDesktop.
- [x] Keep the architecture merge on app-page for Explore.

## Explore

- [x] Rank available apps using the configured sources and local catalogue. Exclude installed apps.
- [x] Rotate featured apps daily and show their screenshots in the NativeDesktop carousel.
- [x] Group related categories and show short shelves of apps with keyboard navigation.
- [x] Require Arch AppStream data and explain how to install it when it is missing.
- [x] Show local apps first, fetch missing or stale catalogues automatically and offer a retry after failure.
- [x] Read installed icons from Flatpak exports or the package's desktop entry when needed.
- [x] Check small catalogues, first start and a filled page at normal and large window sizes in both colour schemes.
- [x] Capture the real front page with repository and Flatpak metadata.
- [ ] Verify the merged app page and Explore together on both architectures.
- [x] Let horizontal shelves and the featured carousel scroll to the pane edges at every width.
