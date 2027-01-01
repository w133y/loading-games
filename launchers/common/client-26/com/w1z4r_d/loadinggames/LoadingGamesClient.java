package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import org.lwjgl.sdl.SDLHints;

/** What the mod does in the running game. The mixins only call it. */
public final class LoadingGamesClient {
    private static Runnable loadingFinished;
    private static boolean staysOnScreen;

    private LoadingGamesClient() {}

    /** @param whenLoaded tells the games about the end of the loading */
    public static void start(Runnable whenLoaded) {
        loadingFinished = whenLoaded;
        keepOnScreen(LoadingGames.isOpen());
    }

    public static void tick() {
        // The launcher notices the end of the loading earlier. This is for a loading screen that it
        // does not know, because the usual one is switched off or replaced.
        if (loadingFinished != null && Minecraft.getInstance().gui.overlay() == null) {
            loadingFinished.run();
            loadingFinished = null;
        }
        keepOnScreen(LoadingGames.isOpen());
    }

    /** The icon for this screen, or null. */
    public static Button icon(Screen screen) {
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
     * would happen on every click on it.
     */
    private static void keepOnScreen(boolean stay) {
        if (stay != staysOnScreen) {
            staysOnScreen = stay;
            SDLHints.SDL_SetHint(SDLHints.SDL_HINT_VIDEO_MINIMIZE_ON_FOCUS_LOSS, stay ? "0" : "auto");
        }
    }
}
