<h1 align="center">Store</h1>

<p align="center">An app store for Arch Linux that searches pacman repositories, Flatpak remotes and the AUR in one window.</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/readme/explore-light.webp">
    <img src="docs/readme/explore-dark.webp" width="860" alt="Explore features 0 A.D. above the categories and popular apps.">
  </picture>
</p>

An app's page shows its screenshots, the download size and the space it takes once installed.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/readme/app-light.webp">
    <img src="docs/readme/app-dark.webp" width="860" alt="The second screenshot shows Carthaginian ships. The 0 A.D. Flatpak needs a 1.9 GB download and 3.7 GB on disk.">
  </picture>
</p>

## Choose where an app comes from

A search for `music` finds players like Amberol alongside MusicBrainz Picard, which tags your collection.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/readme/results-light.webp">
    <img src="docs/readme/results-dark.webp" width="860" alt="Search results for music: Music and Amberol from Flathub, MusicBrainz Picard from Arch Linux, and Lollypop.">
  </picture>
</p>

When several sources offer the same app, open the source menu to compare versions.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/readme/picker-light.webp">
    <img src="docs/readme/picker-dark.webp" width="860" alt="Blender's source menu lists the Arch package, the Flathub release and an AUR build.">
  </picture>
</p>

## Review an AUR package

Store shows you the `PKGBUILD` before it builds an AUR package under your account.
If the package includes a pacman hook or a system service that can run as root, Store asks you to review it before installation.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/readme/recipe-light.webp">
    <img src="docs/readme/recipe-dark.webp" width="860" alt="The end of Krita's PKGBUILD with its build and packaging commands, above the buttons Cancel and Build and install.">
  </picture>
</p>

## Know what runs on ARM

On an ARM computer, Apple silicon included, the app page says whether an app runs natively.
x86 Flatpaks can run through [FEX](https://fex-emu.com), and the page says when that is set up.

## Keep your apps in Git

[FormalSpec](https://github.com/FormalStudio/formalspec) keeps your machine's configuration in Git.
With it, installing an app is a commit: Store adds the app to your spec, applies it and pushes it.
In Settings you choose the file and whether the app goes in the list for **This user** or **This machine**.
Apps on either list install for everyone on the machine. Store also uses FormalSpec to update and remove apps in the chosen list.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/readme/arm-light.webp">
    <img src="docs/readme/arm-dark.webp" width="860" alt="SuperTuxKart's app page shows the FormalSpec destination and native ARM support.">
  </picture>
</p>

## Update apps and system packages

Update one Flatpak or AUR package on its own, or choose **Update all** to include system packages.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/readme/updates-light.webp">
    <img src="docs/readme/updates-dark.webp" width="860" alt="Amberol and Music have individual update buttons. Inkscape and Picard appear under System packages.">
  </picture>
</p>

## Install on Arch Linux

On the [releases page](https://github.com/FormalStudio/store/releases), choose the pre-release with the highest number after `.r`.
Download the `.pkg.tar.zst` for your architecture (`x86_64` or `aarch64`) and its `.sha256` file.
Put both files in an empty directory and run these commands there.

```sh
sha256sum -c dwerg-store-*.pkg.tar.zst.sha256 &&
  sudo pacman -S --needed archlinux-appstream-data polkit flatpak &&
  sudo pacman -U dwerg-store-*.pkg.tar.zst
```

To include Flathub, add it as a system remote.

```sh
sudo flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
```

If you already use FormalSpec, Store finds your spec and uses it from the start.

Open **Store** from your application menu or run `dwerg-store`.
