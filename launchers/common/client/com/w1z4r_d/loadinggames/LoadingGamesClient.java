package com.w1z4r_d.loadinggames;

import com.mojang.blaze3d.platform.Window;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;

/** What the mod does in the running game. The mixins and the events of a mod loader only call it. */
public final class LoadingGamesClient {
    private static Runnable loadingFinished;
    private static boolean staysOnScreen;
    private static Window window;

    private LoadingGamesClient() {}

    /** @param whenLoaded tells the games about the end of the loading */
    public static void start(Runnable whenLoaded) {
        loadingFinished = whenLoaded;
        keepOnScreen(LoadingGames.isOpen());
    }

    /** To be called as soon as there is a window, if the mod starts before that. */
    static void windowExists() {
        keepOnScreen(LoadingGames.isOpen());
    }

    /**
     * Minecraft itself knows its window only a while later.
     *
     * @return true if it can be seen already
     */
    public static boolean windowConstructed(Window constructed) {
        window = constructed;
        keepOnScreen(LoadingGames.isOpen());
        return !Game.SHOWS_WINDOW_LATER;
    }

    public static void tick() {
        // The launcher notices the end of the loading earlier. This is for a loading screen that it
        // does not know, because the usual one is switched off or replaced.
        if (loadingFinished != null && !Game.isLoading()) {
            loadingFinished.run();
            loadingFinished = null;
        }
        keepOnScreen(LoadingGames.isOpen());
        if (LoadingGames.switchesFullScreen()) {
            Game.switchFullScreen();
        }
    }

    /** The icon for this screen, or null. */
    public static MinigameIcon icon(Screen screen) {
        return screen instanceof TitleScreen && LoadingGames.canReopen()
                ? new MinigameIcon(screen.width, screen.height)
                : null;
    }

    public static void screenClosed(Screen screen) {
        if (screen instanceof TitleScreen) {
            LoadingGames.hide();
        }
    }

    static void openOrClose() {
        // Before the panel takes the keyboard.
        keepOnScreen(true);
        LoadingGames.toggle();
    }

    /**
     * A full screen game minimizes itself when it loses the keyboard. While the panel is open, that
     * would happen on every click on it, so the panel decides then, see window.rs.
     */
    private static void keepOnScreen(boolean stay) {
        if (stay == staysOnScreen) {
            return;
        }
        // Newer mod loaders construct the mods before the game.
        if (window == null && Minecraft.getInstance() != null) {
            window = Minecraft.getInstance().getWindow();
        }
        if (window != null) {
            staysOnScreen = stay;
            Game.minimizeOnFocusLoss(window, !stay);
        }
    }
}
