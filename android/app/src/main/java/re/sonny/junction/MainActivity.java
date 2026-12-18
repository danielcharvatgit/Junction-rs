package re.sonny.junction;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.widget.Button;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * Welcome screen (opened from the launcher): shows whether Junction Rust is
 * the default browser, or a button to make it one. When it is the default,
 * the browser-select window opens right away with an empty location.
 */
public class MainActivity extends Activity {
    static final String TAG_DEFAULT_MESSAGE = "default-message";
    static final String TAG_SET_DEFAULT = "set-default";

    private TextView message;
    private Button setDefault;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        setTitle(Core.name());

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setGravity(Gravity.CENTER);
        int pad = dp(24);
        root.setPadding(pad, pad, pad, pad);

        ImageView icon = new ImageView(this);
        icon.setImageResource(R.mipmap.ic_launcher);
        root.addView(icon, new LinearLayout.LayoutParams(dp(128), dp(128)));

        TextView title = new TextView(this);
        title.setText(Core.name());
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 24);
        title.setGravity(Gravity.CENTER);
        title.setPadding(0, dp(16), 0, 0);
        root.addView(title);

        TextView version = new TextView(this);
        version.setText("Version " + Core.version());
        version.setGravity(Gravity.CENTER);
        root.addView(version);

        message = new TextView(this);
        message.setText(Core.defaultMessage());
        message.setTag(TAG_DEFAULT_MESSAGE);
        message.setGravity(Gravity.CENTER);
        message.setPadding(0, dp(24), 0, 0);
        root.addView(message);

        setDefault = new Button(this);
        setDefault.setText("Set " + Core.name() + " as default browser");
        setDefault.setTag(TAG_SET_DEFAULT);
        setDefault.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                DefaultBrowser.request(MainActivity.this);
            }
        });
        LinearLayout.LayoutParams buttonParams = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        buttonParams.topMargin = dp(24);
        root.addView(setDefault, buttonParams);

        Button open = new Button(this);
        open.setText("Open a link…");
        open.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                openChooser();
            }
        });
        root.addView(open);

        setContentView(root);

        // The default browser starts with the browser-select window.
        if (state == null && DefaultBrowser.isDefault(this)) {
            openChooser();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        update();
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        update();
    }

    @Override
    public boolean onKeyUp(int keyCode, KeyEvent event) {
        if (keyCode == KeyEvent.KEYCODE_ESCAPE) {
            finish();
            return true;
        }
        return super.onKeyUp(keyCode, event);
    }

    /** The message instead of the button when Junction Rust is the default. */
    private void update() {
        boolean isDefault = DefaultBrowser.isDefault(this);
        message.setVisibility(isDefault ? View.VISIBLE : View.GONE);
        setDefault.setVisibility(isDefault ? View.GONE : View.VISIBLE);
    }

    private void openChooser() {
        startActivity(new Intent(this, ChooserActivity.class));
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }
}
