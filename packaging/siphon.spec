Name: siphon
Version: %{app_version}
Release: 1
Summary: Download videos and extract audio with GTK and libadwaita
License: MIT
URL: https://github.com/ethanffu/siphon
Requires: gtk4 >= 4.14, libadwaita >= 1.5, ffmpeg-free, yt-dlp
ExclusiveArch: x86_64
%global debug_package %{nil}

%description
A GNOME desktop application for downloading media and combining local tracks.

%install
cp -r %{_sourcedir}/usr %{buildroot}/

%files
/usr/bin/siphon
/usr/share/applications/io.github.ethanffu.Siphon.desktop
/usr/share/metainfo/io.github.ethanffu.Siphon.metainfo.xml
/usr/share/icons/hicolor/scalable/apps/io.github.ethanffu.Siphon.svg
%license /usr/share/licenses/siphon
