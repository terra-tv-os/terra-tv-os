// Settings for every web app, written to its Firefox profile at each launch.
user_pref("media.eme.enabled", true);
user_pref("media.ffmpeg.vaapi.enabled", true);
user_pref("media.autoplay.default", 0);
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.sessionstore.resume_from_crash", false);
user_pref("browser.link.open_newwindow", 1);
user_pref("browser.translations.automaticallyPopup", false);
user_pref("browser.cache.disk.smart_size.enabled", false);
user_pref("browser.cache.disk.capacity", 131072);
user_pref("dom.ipc.processCount", 2);
user_pref("full-screen-api.warning.timeout", 0);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);
user_pref("layout.css.devPixelsPerPx", "1.25");
// Loads Terra's own arrow-key extension, which is installed by the system package.
user_pref("xpinstall.signatures.required", false);
user_pref("extensions.autoDisableScopes", 0);
