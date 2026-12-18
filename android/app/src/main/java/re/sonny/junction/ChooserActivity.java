package re.sonny.junction;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.res.TypedArray;
import android.net.Uri;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputType;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.widget.Button;
import android.widget.EditText;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * The browser-select window: the link in an editable field, and the apps
 * that can open it, in the order the Rust core decides (recently used first).
 */
public class ChooserActivity extends Activity {
    private static final String PREFS = "junction";
    private static final String RECENT = "recent";

    private EditText location;
    private Button copy;
    private Button close;
    private LinearLayout tiles;
    /** Scheme of the listed options, to refresh them when it changes. */
    private String listedScheme;
    private final Map<String, ResolveInfo> options = new HashMap<>();

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        setTitle(Core.name());
        build();
        load(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        load(intent);
    }

    private void build() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        int pad = dp(12);
        root.setPadding(pad, pad, pad, pad);

        // Window elements: location, copy, close.
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);

        location = new EditText(this);
        location.setSingleLine(true);
        location.setHint("Link");
        location.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        location.setImeOptions(EditorInfo.IME_ACTION_GO);
        location.setSelectAllOnFocus(false);
        location.setOnEditorActionListener(new TextView.OnEditorActionListener() {
            @Override
            public boolean onEditorAction(TextView v, int actionId, KeyEvent event) {
                if (tiles.getChildCount() > 0) {
                    tiles.getChildAt(0).performClick();
                }
                return true;
            }
        });
        location.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {}

            @Override
            public void onTextChanged(CharSequence s, int start, int before, int count) {}

            @Override
            public void afterTextChanged(Editable s) {
                String scheme = schemeOf(s.toString());
                if (!TextUtils.equals(scheme, listedScheme)) {
                    list(scheme);
                }
            }
        });
        bar.addView(location, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));

        copy = new Button(this);
        copy.setText("Copy");
        copy.setContentDescription("Copy to Clipboard");
        copy.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                ClipboardManager clipboard = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
                if (clipboard != null) {
                    clipboard.setPrimaryClip(ClipData.newPlainText("link", location.getText()));
                }
                finish();
            }
        });
        bar.addView(copy);

        close = new Button(this);
        close.setText("✕");
        close.setContentDescription("Close");
        close.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                finish();
            }
        });
        bar.addView(close);
        root.addView(bar);

        HorizontalScrollView scroll = new HorizontalScrollView(this);
        tiles = new LinearLayout(this);
        tiles.setOrientation(LinearLayout.HORIZONTAL);
        scroll.addView(tiles);
        LinearLayout.LayoutParams scrollParams = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        scrollParams.topMargin = dp(12);
        root.addView(scroll, scrollParams);

        setContentView(root);
    }

    /** Show the link of an intent (opened, shared, or none). */
    private void load(Intent intent) {
        String text = "";
        if (Intent.ACTION_VIEW.equals(intent.getAction()) && intent.getData() != null) {
            text = intent.getDataString();
        } else if (Intent.ACTION_SEND.equals(intent.getAction())) {
            CharSequence shared = intent.getCharSequenceExtra(Intent.EXTRA_TEXT);
            text = shared == null ? "" : shared.toString();
        }
        String[] link = Core.classify(text);
        String value = link != null && link.length == 3 ? link[0] : text.trim();
        location.setText(value);
        location.setSelection(location.getText().length());
        list(schemeOf(value));
        if (tiles.getChildCount() > 0) {
            tiles.getChildAt(0).requestFocus();
        }
    }

    private static String schemeOf(String text) {
        String[] link = Core.classify(text);
        return link != null && link.length == 3 ? link[1] : "https";
    }

    private static String key(ResolveInfo info) {
        return info.activityInfo.packageName + "/" + info.activityInfo.name;
    }

    /** List the apps that open links of {@code scheme}. */
    private void list(String scheme) {
        listedScheme = scheme;
        PackageManager pm = getPackageManager();
        Intent probe = new Intent(Intent.ACTION_VIEW, Uri.parse(scheme + "://example.org/"));
        if (scheme.equals("http") || scheme.equals("https")) {
            probe.addCategory(Intent.CATEGORY_BROWSABLE);
        } else {
            probe.setData(Uri.parse(scheme + ":"));
        }
        List<ResolveInfo> found = pm.queryIntentActivities(probe, PackageManager.MATCH_ALL);
        options.clear();
        List<String> keys = new ArrayList<>();
        for (ResolveInfo info : found) {
            if (info.activityInfo == null) {
                continue;
            }
            String key = key(info);
            if (!options.containsKey(key)) {
                options.put(key, info);
                keys.add(key);
            }
        }
        String own = getPackageName() + "/" + ChooserActivity.class.getName();
        String[] ordered = Core.order(keys.toArray(new String[0]), recent(), own);

        tiles.removeAllViews();
        if (ordered == null) {
            return;
        }
        for (String key : ordered) {
            ResolveInfo info = options.get(key);
            if (info != null) {
                tiles.addView(tile(pm, key, info));
            }
        }
        if (tiles.getChildCount() == 0) {
            TextView none = new TextView(this);
            none.setText("No application can open this link");
            tiles.addView(none);
        }
    }

    private View tile(PackageManager pm, final String key, final ResolveInfo info) {
        LinearLayout tile = new LinearLayout(this);
        tile.setOrientation(LinearLayout.VERTICAL);
        tile.setGravity(Gravity.CENTER_HORIZONTAL);
        tile.setFocusable(true);
        tile.setClickable(true);
        tile.setPadding(dp(8), dp(8), dp(8), dp(8));
        TypedArray attrs = obtainStyledAttributes(new int[] {android.R.attr.selectableItemBackground});
        tile.setBackground(attrs.getDrawable(0));
        attrs.recycle();
        CharSequence label = info.loadLabel(pm);
        tile.setContentDescription(label);

        ImageView icon = new ImageView(this);
        icon.setImageDrawable(info.loadIcon(pm));
        tile.addView(icon, new LinearLayout.LayoutParams(dp(56), dp(56)));

        TextView name = new TextView(this);
        name.setText(label);
        name.setGravity(Gravity.CENTER_HORIZONTAL);
        name.setMaxLines(2);
        name.setEllipsize(TextUtils.TruncateAt.END);
        tile.addView(name, new LinearLayout.LayoutParams(dp(88), ViewGroup.LayoutParams.WRAP_CONTENT));

        tile.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                open(key, info);
            }
        });
        return tile;
    }

    /** Open the link in the chosen app and remember the choice. */
    private void open(String key, ResolveInfo info) {
        String text = location.getText().toString();
        Intent intent;
        if (text.trim().isEmpty()) {
            // No link: just start the app.
            intent = getPackageManager().getLaunchIntentForPackage(info.activityInfo.packageName);
            if (intent == null) {
                intent = new Intent(Intent.ACTION_VIEW, Uri.parse("https://"));
                intent.setComponent(new ComponentName(info.activityInfo.packageName, info.activityInfo.name));
            }
        } else {
            String[] link = Core.classify(text);
            if (link == null || link.length != 3) {
                Toast.makeText(this, "Not a link: " + text, Toast.LENGTH_SHORT).show();
                return;
            }
            intent = new Intent(Intent.ACTION_VIEW, Uri.parse(link[0]));
            // Android 13+ only delivers to filters that match: web handlers
            // declare BROWSABLE, others (mailto…) may not.
            if (link[1].equals("http") || link[1].equals("https")) {
                intent.addCategory(Intent.CATEGORY_BROWSABLE);
            }
            intent.setComponent(new ComponentName(info.activityInfo.packageName, info.activityInfo.name));
        }
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try {
            startActivity(intent);
        } catch (ActivityNotFoundException | SecurityException e) {
            Toast.makeText(this, e.getMessage(), Toast.LENGTH_SHORT).show();
            return;
        }
        String[] recent = Core.remember(recent(), key);
        if (recent != null) {
            prefs().edit().putString(RECENT, TextUtils.join("\n", recent)).apply();
        }
        finish();
    }

    private SharedPreferences prefs() {
        return getSharedPreferences(PREFS, MODE_PRIVATE);
    }

    private String[] recent() {
        String saved = prefs().getString(RECENT, "");
        return saved.isEmpty() ? new String[0] : saved.split("\n");
    }

    // Keyboard navigation (Nav.java) ----------------------------------------

    private View[] windowElements() {
        return new View[] {location, copy, close};
    }

    private int[] position(View focused) {
        for (int i = 0; i < tiles.getChildCount(); i++) {
            if (tiles.getChildAt(i) == focused) {
                return new int[] {0, i};
            }
        }
        View[] elements = windowElements();
        for (int i = 0; i < elements.length; i++) {
            if (elements[i] == focused) {
                return new int[] {1, i};
            }
        }
        return new int[] {-1, -1};
    }

    private static int navKey(KeyEvent event) {
        switch (event.getKeyCode()) {
            case KeyEvent.KEYCODE_DPAD_LEFT:
                return Nav.LEFT;
            case KeyEvent.KEYCODE_DPAD_RIGHT:
                return Nav.RIGHT;
            case KeyEvent.KEYCODE_DPAD_UP:
                return Nav.UP;
            case KeyEvent.KEYCODE_DPAD_DOWN:
                return Nav.DOWN;
            case KeyEvent.KEYCODE_TAB:
                return event.isShiftPressed() ? Nav.SHIFT_TAB : Nav.TAB;
            default:
                return -1;
        }
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (event.getKeyCode() == KeyEvent.KEYCODE_ESCAPE) {
            if (event.getAction() == KeyEvent.ACTION_UP) {
                finish();
            }
            return true;
        }
        int key = navKey(event);
        if (key < 0) {
            return super.dispatchKeyEvent(event);
        }
        View focused = getCurrentFocus();
        if (focused == location
                && !Nav.leavesText(key, location.getSelectionStart(), location.getSelectionEnd(),
                        location.getText().length())) {
            return super.dispatchKeyEvent(event);
        }
        if (event.getAction() != KeyEvent.ACTION_DOWN) {
            return true;
        }
        // Only real tiles take part (not the "no application" text).
        int tileCount = tiles.getChildCount() > 0 && tiles.getChildAt(0).isFocusable()
                ? tiles.getChildCount() : 0;
        int[] at = position(focused);
        int[] to = Nav.move(new int[] {tileCount, windowElements().length}, at[0], at[1], key);
        if (to != null) {
            View target = to[0] == 0 ? tiles.getChildAt(to[1]) : windowElements()[to[1]];
            target.requestFocus();
        }
        return true;
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }
}
