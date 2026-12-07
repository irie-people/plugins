Video lessons: Instagram needs you to sign in again

The video-lessons listener started you. ${waiting} texted video(s) wait because Instagram wants a login for them (the fetch asks with no login first) and its Chrome profile (${profile}, debugging port ${port}) is signed out, so the fetch can't download them. The account to sign in to, as the settings name it (ig_account): ${account}.

1. Load the video-lessons skill and follow its "Instagram login" notes. The listener runs the profile headless, with no window, so first close a headless one: `node ${skill_dir}/scripts/igclose.mjs ${port} --if-headless` (a windowed one is left open). If the profile isn't running then, start it through `irie away`, which puts its window on a desktop the person isn't looking at (never a window on their desktop, not even behind):
   `"${irie}" away -- open -g -n -a "${chrome_app}" --args --user-data-dir="${profile}" --remote-debugging-port=${port} --no-first-run https://www.instagram.com/`
   It exits 3 when a window stayed in sight: tell the person at once. When the settings name an account, get the form ready with `node ${skill_dir}/scripts/iglogin.mjs ${port} <that account>`; otherwise the person types their username too. Never type a password, never sign in to any other account, and never fetch a password from a password manager.
2. Tell the person in one short line that the sign-in window waits on another desktop (Mission Control shows it) and what to do there: type the password, then any code Instagram asks for.
3. Wait in the background: `node ${skill_dir}/scripts/igcookies.mjs ${port} --wait 86400`. When it says signed-in, end your turn with one line saying so. The listener fetches the waiting videos by itself within 15 minutes; don't run process.sh yourself.
