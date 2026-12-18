package re.sonny.junction;

/**
 * Keyboard navigation of the browser-select window, like the desktop app
 * (src/ui/nav.rs), on two groups: 0 = the application tiles,
 * 1 = the window elements (location, copy, close).
 *
 * <ul>
 *   <li>Left / Right cycle (wrapping) within the current group;</li>
 *   <li>Up / Down move between the tiles and the window elements;</li>
 *   <li>Tab / Shift+Tab go through every element (tiles, then window
 *       elements), wrapping.</li>
 * </ul>
 *
 * Plain Java, so it is tested on the desktop JVM (android/test).
 */
final class Nav {
    static final int LEFT = 0;
    static final int RIGHT = 1;
    static final int UP = 2;
    static final int DOWN = 3;
    static final int TAB = 4;
    static final int SHIFT_TAB = 5;

    private Nav() {}

    /**
     * Where the focus goes from element {@code index} of {@code group} for
     * {@code key}: {group, index}, or null to keep it (nothing to move to).
     */
    static int[] move(int[] sizes, int group, int index, int key) {
        if (group < 0 || group >= sizes.length || index < 0 || index >= sizes[group]) {
            return firstElement(sizes);
        }
        int size = sizes[group];
        switch (key) {
            case LEFT:
                return size > 1 ? new int[] {group, (index + size - 1) % size} : null;
            case RIGHT:
                return size > 1 ? new int[] {group, (index + 1) % size} : null;
            case UP:
            case DOWN: {
                int other = (group + 1) % sizes.length;
                return other != group && sizes[other] > 0 ? new int[] {other, 0} : null;
            }
            case TAB:
            case SHIFT_TAB: {
                int total = 0;
                for (int s : sizes) {
                    total += s;
                }
                if (total < 2) {
                    return null;
                }
                int flat = index;
                for (int g = 0; g < group; g++) {
                    flat += sizes[g];
                }
                flat = (flat + (key == TAB ? 1 : total - 1)) % total;
                for (int g = 0; g < sizes.length; g++) {
                    if (flat < sizes[g]) {
                        return new int[] {g, flat};
                    }
                    flat -= sizes[g];
                }
                return null;
            }
            default:
                return null;
        }
    }

    /** Leave a text field with Left/Right only at its start/end. */
    static boolean leavesText(int key, int selectionStart, int selectionEnd, int length) {
        if (selectionStart != selectionEnd) {
            return false;
        }
        if (key == LEFT) {
            return selectionStart == 0;
        }
        if (key == RIGHT) {
            return selectionEnd == length;
        }
        return true;
    }

    private static int[] firstElement(int[] sizes) {
        for (int g = 0; g < sizes.length; g++) {
            if (sizes[g] > 0) {
                return new int[] {g, 0};
            }
        }
        return null;
    }
}
