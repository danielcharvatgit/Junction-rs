.PHONY: dev build run-host flatpak flatpak-local-remote bundle test clean

dev:
	@ # mkdir -p ~/.local/share/fonts
	@ # fc-cache ~/.local/share/fonts/
	@ # mkdir -p /tmp/Junction
	@ glib-compile-schemas --strict ./data
	@ ./src/local.js

build:
	# meson --reconfigure --prefix ${PWD}/install build
	meson --prefix ${PWD}/install build
	ninja -C build install

run-host:
	make clean
	make build
	GSETTINGS_SCHEMA_DIR=./data ./install/bin/cz.junction_rs.Junction_Rs

flatpak:
	flatpak-builder --user --force-clean --sandbox --install-deps-from=flathub --install flatpak cz.junction_rs.Junction_Rs.json
	# flatpak run cz.junction_rs.Junction_Rs https://gnome.org

# Useful for previewing in GNOME Software
# https://gitlab.gnome.org/bertob/app-ideas/-/issues/116#note_1290065
flatpak-local-remote:
	flatpak-builder --user  --force-clean --repo=repo --install-deps-from=flathub flatpak cz.junction_rs.Junction_Rs.json
	flatpak --user remote-add --no-gpg-verify --if-not-exists Junction repo
	flatpak --user install --reinstall --assumeyes Junction cz.junction_rs.Junction_Rs
	# flatpak run cz.junction_rs.Junction_Rs

bundle:
	flatpak-builder --user  --force-clean --repo=repo --install-deps-from=flathub flatpak cz.junction_rs.Junction_Rs.json
	flatpak build-bundle repo Junction.flatpak cz.junction_rs.Junction_Rs --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo

test:
	./node_modules/.bin/eslint --cache .
	./troll/tst/bin.js test/*.test.js
	# flatpak run org.freedesktop.appstream-glib validate data/cz.junction_rs.Junction_Rs.metainfo.xml
	flatpak run --command="desktop-file-validate" --file-forwarding org.gnome.Sdk//49 --no-hints @@ data/cz.junction_rs.Junction_Rs.desktop @@
	# gtk4-builder-tool validate src/*.ui
	flatpak-builder --show-manifest cz.junction_rs.Junction_Rs.json > /dev/null
# find po/ -type f -name "*.po" -print0 | xargs -0 -n1 msgfmt -o /dev/null --check

clean:
	rm -rf build builddir install .eslintcache
	rm -f ~/.local/share/applications/cz.junction_rs.Junction_Rs.desktop
	rm -f ~/.local/share/dbus-1/services/cz.junction_rs.Junction_Rs.service
	rm -f ~/.local/share/icons/hicolor/symbolic/apps/cz.junction_rs.Junction_Rs-symbolic.svg
	rm -f ~/.local/share/icons/hicolor/scalable/apps/cz.junction_rs.Junction_Rs.svg
	update-desktop-database ~/.local/share/applications

# dev:
# 	# service file
# 	mkdir -p ~/.local/share/dbus-1/services
# 	cp data/cz.junction_rs.Junction_Rs.service ~/.local/share/dbus-1/services/
# 	sed -i "/^Exec=/s#=.*#=${PWD}\/cz\.junction_rs\.Junction_Rs --gapplication-service#" ~/.local/share/dbus-1/services/cz.junction_rs.Junction_Rs.service
# 	# icons
# 	cp data/icons/cz.junction_rs.Junction_Rs-symbolic.svg ~/.local/share/icons/hicolor/symbolic/apps/
# 	cp data/icons/cz.junction_rs.Junction_Rs.svg ~/.local/share/icons/hicolor/scalable/apps/
# 	gtk4-update-icon-cache -qtf ~/.local/share/icons/hicolor/
# 	# desktop file
# 	cp data/cz.junction_rs.Junction_Rs.desktop ~/.local/share/applications/
# 	desktop-file-edit --set-key=Exec --set-value="${PWD}/cz.junction_rs.Junction_Rs %u" ~/.local/share/applications/cz.junction_rs.Junction_Rs.desktop
# 	desktop-file-edit --set-key=Icon --set-value="${PWD}/data/icons/cz.junction_rs.Junction_Rs.svg" ~/.local/share/applications/cz.junction_rs.Junction_Rs.desktop
# 	update-desktop-database ~/.local/share/applications
