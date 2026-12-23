# Projectivy integration

The Projectivy tab displays screenshots from an authorized Fire TV and provides directional, OK, and Back controls. Open Projectivy Settings launches the native settings action. Changes are saved by Projectivy on the Fire TV; the screen refreshes after each command or when Refresh Screen is clicked.

The Eric's TV preset lives in `src/erics-tv-preset.json`. `scripts/Apply-EricsTv.ps1` applies it through Projectivy's native controls and checks app order and minimum focused-card size. The preset targets Projectivy 4.74 with an English interface and the tested 1080p keyboard layout. Missing apps are reported.

The experimental backup importer is not used by the active updater. No personal Projectivy backups are included.
