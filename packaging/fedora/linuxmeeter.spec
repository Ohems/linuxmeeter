# Packages an already-built release binary; use build-rpm.sh, which passes
# `version` and `root` (the repository). For Fedora 44 and newer.
%global debug_package %{nil}
# Our own LADSPA plugin is not a library for other packages.
%global __provides_exclude_from ^%{_prefix}/lib/linuxmeeter/.*$

Name:           linuxmeeter
Version:        %{version}
Release:        1
Summary:        VoiceMeeter-style virtual audio mixer for PipeWire
License:        GPL-3.0-or-later
URL:            https://github.com/Schnubbirunkel/linuxmeeter
ExclusiveArch:  x86_64

# Linked libraries are found by rpm. These are loaded or run instead:
# the LV2 host of PipeWire's filter-chain (a package of its own on Fedora),
# the LSP plugins, the tray library, and pw-top/pw-dump for the clock helper.
Requires:       pipewire
Requires:       pipewire-module-filter-chain-lv2
Requires:       pipewire-utils
Requires:       wireplumber
Requires:       lsp-plugins-lv2
Requires:       libayatana-appindicator-gtk3
Requires:       hicolor-icon-theme
Recommends:     pipewire-pulseaudio

%description
Route programs and microphones through gate, compressor and EQ into
hardware outputs and virtual microphones, with profiles, global
shortcuts and gain-reduction displays.

%install
cd "%{root}"
install -Dm755 target/release/linuxmeeter %{buildroot}%{_bindir}/linuxmeeter
install -Dm755 target/release/liblm_denoise.so %{buildroot}%{_prefix}/lib/linuxmeeter/liblm_denoise.so
install -Dm644 packaging/linuxmeeter.desktop %{buildroot}%{_datadir}/applications/linuxmeeter.desktop
install -Dm644 src-tauri/icons/icon.png %{buildroot}%{_datadir}/icons/hicolor/512x512/apps/linuxmeeter.png
install -Dm644 src-tauri/icons/128x128.png %{buildroot}%{_datadir}/icons/hicolor/128x128/apps/linuxmeeter.png
install -Dm644 src-tauri/icons/32x32.png %{buildroot}%{_datadir}/icons/hicolor/32x32/apps/linuxmeeter.png
install -Dm644 LICENSE %{buildroot}%{_licensedir}/linuxmeeter/LICENSE
install -Dm644 crates/lm-denoise/COPYING.rnnoise %{buildroot}%{_licensedir}/linuxmeeter/COPYING.rnnoise

%files
%license %{_licensedir}/linuxmeeter
%{_bindir}/linuxmeeter
%{_prefix}/lib/linuxmeeter
%{_datadir}/applications/linuxmeeter.desktop
%{_datadir}/icons/hicolor/*/apps/linuxmeeter.png
