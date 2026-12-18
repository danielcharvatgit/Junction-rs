package cz.junction_rs;

import java.util.Arrays;

/**
 * Runs the Android app's Rust core (the JNI library built for this machine)
 * and its keyboard navigation in a desktop JVM. Started by build.py
 * (`./build.py android-test`, and in the container of `./build.py apk`), which compiles Core.java, Nav.java and this file.
 */
public final class CoreTest {
    private static int failures = 0;

    private static void check(boolean ok, String what) {
        if (!ok) {
            failures++;
            System.out.println("FAIL " + what);
        }
    }

    private static void equal(Object actual, Object expected, String what) {
        boolean ok = actual instanceof Object[] && expected instanceof Object[]
                ? Arrays.equals((Object[]) actual, (Object[]) expected)
                : expected == null ? actual == null : expected.equals(actual);
        if (!ok) {
            failures++;
            String a = actual instanceof Object[] ? Arrays.toString((Object[]) actual) : String.valueOf(actual);
            String e = expected instanceof Object[] ? Arrays.toString((Object[]) expected) : String.valueOf(expected);
            System.out.println("FAIL " + what + ": got " + a + ", expected " + e);
        }
    }

    private static String[] s(String... items) {
        return items;
    }

    private static void core(String version) {
        equal(Core.name(), "Junction Rust", "name");
        equal(Core.version(), version, "version");
        equal(Core.defaultMessage(), "Junction Rust is default for opening links", "defaultMessage");

        equal(Core.classify("Look: https://example.org/a."),
                s("https://example.org/a", "https", "x-scheme-handler/https"), "classify shared text");
        equal(Core.classify("example.org"),
                s("https://example.org", "https", "x-scheme-handler/https"), "classify domain");
        equal(Core.classify("x-junction://http://x.org"),
                s("http://x.org", "http", "x-scheme-handler/http"), "classify x-junction");
        equal(Core.classify("no link"), s(), "classify no link");
        equal(Core.classify(null), s(), "classify null");
        equal(Core.classify("žluťoučký kůň https://ex.cz/ü"),
                s("https://ex.cz/ü", "https", "x-scheme-handler/https"), "classify unicode");

        String own = "cz.junction_rs.Junction_Rs/cz.junction_rs.ChooserActivity";
        equal(Core.order(s("org.mozilla.firefox/A", own, "com.android.chrome/B"),
                        s("com.android.chrome/B", "gone/X", own), own),
                s("com.android.chrome/B", "org.mozilla.firefox/A"), "order");
        equal(Core.order(s(), s(), own), s(), "order empty");
        equal(Core.order(null, null, null), s(), "order nulls");
        equal(Core.order(s("a", null, "b"), s("b"), ""), s("b", "a"), "order null element");

        equal(Core.remember(s("a", "b", "c"), "c"), s("c", "a", "b"), "remember");
        String[] many = new String[20];
        for (int i = 0; i < many.length; i++) {
            many[i] = "k" + i;
        }
        String[] after = Core.remember(many, "new");
        equal(after.length, 10, "remember keeps 10");
        equal(after[0], "new", "remember first");
    }

    private static void nav() {
        int[] sizes = {3, 3}; // 3 tiles; location, copy, close
        equal(box(Nav.move(sizes, 0, 2, Nav.RIGHT)), box(new int[] {0, 0}), "right wraps in tiles");
        equal(box(Nav.move(sizes, 0, 0, Nav.LEFT)), box(new int[] {0, 2}), "left wraps in tiles");
        equal(box(Nav.move(sizes, 1, 2, Nav.RIGHT)), box(new int[] {1, 0}), "right wraps in window elements");
        equal(box(Nav.move(sizes, 0, 1, Nav.UP)), box(new int[] {1, 0}), "up: tiles -> window elements");
        equal(box(Nav.move(sizes, 1, 2, Nav.DOWN)), box(new int[] {0, 0}), "down: window elements -> tiles");
        equal(box(Nav.move(sizes, 0, 2, Nav.TAB)), box(new int[] {1, 0}), "tab: last tile -> location");
        equal(box(Nav.move(sizes, 1, 2, Nav.TAB)), box(new int[] {0, 0}), "tab wraps");
        equal(box(Nav.move(sizes, 0, 0, Nav.SHIFT_TAB)), box(new int[] {1, 2}), "shift+tab wraps back");
        equal(box(Nav.move(sizes, 1, 0, Nav.SHIFT_TAB)), box(new int[] {0, 2}), "shift+tab: location -> last tile");
        // Tab visits every element once.
        int[] at = {0, 0};
        int visited = 0;
        do {
            at = Nav.move(sizes, at[0], at[1], Nav.TAB);
            visited++;
        } while (!(at[0] == 0 && at[1] == 0) && visited < 100);
        equal(visited, 6, "tab cycle length");
        // No tiles: up/down stay, focus enters the window elements.
        int[] none = {0, 3};
        check(Nav.move(none, 1, 0, Nav.UP) == null, "up without tiles stays");
        equal(box(Nav.move(none, -1, -1, Nav.TAB)), box(new int[] {1, 0}), "nothing focused -> first element");
        check(Nav.move(new int[] {1, 3}, 0, 0, Nav.LEFT) == null, "single tile: left stays");
        // Text field: leave only at the ends, never with a selection.
        check(Nav.leavesText(Nav.LEFT, 0, 0, 5), "left at start leaves");
        check(!Nav.leavesText(Nav.LEFT, 2, 2, 5), "left inside stays");
        check(Nav.leavesText(Nav.RIGHT, 5, 5, 5), "right at end leaves");
        check(!Nav.leavesText(Nav.RIGHT, 0, 5, 5), "selection stays");
        check(Nav.leavesText(Nav.TAB, 2, 2, 5), "tab leaves");
    }

    private static String box(int[] position) {
        return position == null ? "null" : position[0] + "," + position[1];
    }

    public static void main(String[] args) {
        core(args.length > 0 ? args[0] : "");
        nav();
        if (failures > 0) {
            System.out.println(failures + " failure(s)");
            System.exit(1);
        }
        System.out.println("CoreTest: all passed");
    }
}
