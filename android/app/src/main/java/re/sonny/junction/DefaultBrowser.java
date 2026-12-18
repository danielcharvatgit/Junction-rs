package re.sonny.junction;

import android.app.Activity;
import android.app.role.RoleManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;

/** Whether Junction Rust is the default browser, and making it one. */
final class DefaultBrowser {
    static final int REQUEST_ROLE = 1;

    private DefaultBrowser() {}

    static Intent webIntent() {
        Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse("https://example.org/"));
        intent.addCategory(Intent.CATEGORY_BROWSABLE);
        return intent;
    }

    static boolean isDefault(Context context) {
        if (Build.VERSION.SDK_INT >= 29) {
            RoleManager roles = context.getSystemService(RoleManager.class);
            if (roles != null && roles.isRoleAvailable(RoleManager.ROLE_BROWSER)) {
                return roles.isRoleHeld(RoleManager.ROLE_BROWSER);
            }
        }
        ResolveInfo info = context.getPackageManager()
                .resolveActivity(webIntent(), PackageManager.MATCH_DEFAULT_ONLY);
        return info != null
                && info.activityInfo != null
                && context.getPackageName().equals(info.activityInfo.packageName);
    }

    /** Ask Android to make Junction Rust the default browser. */
    static void request(Activity activity) {
        if (Build.VERSION.SDK_INT >= 29) {
            RoleManager roles = activity.getSystemService(RoleManager.class);
            if (roles != null && roles.isRoleAvailable(RoleManager.ROLE_BROWSER)) {
                activity.startActivityForResult(
                        roles.createRequestRoleIntent(RoleManager.ROLE_BROWSER), REQUEST_ROLE);
                return;
            }
        }
        Intent settings = new Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS);
        if (settings.resolveActivity(activity.getPackageManager()) == null) {
            settings = new Intent(Settings.ACTION_SETTINGS);
        }
        activity.startActivityForResult(settings, REQUEST_ROLE);
    }
}
