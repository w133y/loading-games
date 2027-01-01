package com.w1z4r_d.loadinggames.games;

/** Entry points of the native library. Call only after the library has been loaded. */
final class Native {
    static final int LOADED = 0;
    static final int FAILED = 1;

    private Native() {}

    /**
     * @param themeDir    folder with the pictures of a modpack author, may be missing
     * @param screen      see {@link LoadingScreen#numbers}
     * @param colorScheme 0 is red, 1 is black
     * @param colors      background, foreground, muted and faint, negative if not set
     * @param background  false draws only the game itself over the loading screen
     * @param names       of all games
     * @param games       numbers of the games to choose from, never empty
     * @param firstGame   one of them
     * @param reopen      wait for {@link #toggle()} after the loading
     */
    static native void start(String dataDir, String themeDir, int[] screen, int colorScheme, int[] colors,
            boolean background, String[] names, int[] games, int firstGame, int maxFps, boolean effects,
            boolean reopen);

    /** See {@link LoadingGames#windowShown}. */
    static native void windowShown();

    /** See {@link LoadingGames#windowCloses}. */
    static native void windowCloses();

    /** See {@link LoadingGames#takesKeysOfGame}. */
    static native boolean takesKeysOfGame();

    /** See {@link LoadingGames#switchesFullScreen}. */
    static native boolean switchesFullScreen();

    /** See {@link Progress}. */
    static native void progress(float value, String main, String detail);

    static native void finish(int reason);

    /** Opens the hidden panel or hides the open one. */
    static native void toggle();

    static native void hide();

    /** False when the panel can not be opened again, for example after an error. */
    static native boolean isAlive();

    /** True from the start until the panel has disappeared, and again after {@link #toggle()}. */
    static native boolean isOpen();
}
