LINUX BRIDGE — UBUNTU SETUP FOR OMNIRIG

Copy this entire Linux Bridge folder to the USB drive and open it from Ubuntu.

ONE-CLICK METHOD
1. Right-click "Run Linux Bridge Setup.desktop" and choose Allow Launching.
2. Double-click it and choose Run.
3. Enter the Ubuntu administrator password when requested.
4. Leave the terminal open until it says "Linux Bridge is ready for OmniRig."

Ubuntu may open a new .desktop file as text until "Allow Launching" is selected.

TERMINAL FALLBACK
Open a terminal inside this folder and run:

  bash ./lb.sh

After setup, Linux Bridge displays the username, IP address, and port to save by
right-clicking the Ubuntu VM in OmniRig. The password may be left blank because
the setup installs OmniRig's shared SSH key.
