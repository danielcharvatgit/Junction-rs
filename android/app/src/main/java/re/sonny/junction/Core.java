package re.sonny.junction;

/**
 * The Rust core (android/rust, libjunction_android.so), shared with the
 * desktop app through the junction-core crate.
 */
public final class Core {
    static {
        System.loadLibrary("junction_android");
    }

    private Core() {}

    /** "Junction Rust" */
    public static native String name();

    /** "1.13.1" */
    public static native String version();

    /** "Junction Rust is default for opening links" */
    public static native String defaultMessage();

    /**
     * The link in some text (a link, a bare domain, shared text):
     * {location, scheme, contentType}, or an empty array without a link.
     */
    public static native String[] classify(String input);

    /** Option keys to show: recently used first, {@code own} left out. */
    public static native String[] order(String[] candidates, String[] recent, String own);

    /** The recently used keys after {@code key} was used. */
    public static native String[] remember(String[] recent, String key);
}
