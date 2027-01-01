package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import org.lwjgl.glfw.GLFW;

/** What the mod does in the running game. The events of a mod loader only call it. */
public final class LoadingGamesClient {
    private static Runnable loadingFinished;
    private static boolean staysOnScreen;

    private LoadingGamesClient() {}

    /** @param whenLoaded tells the games about the end of the loading */
    public static void start(Runnable whenLoaded) {
        loadingFinished = whenLoaded;
        windowExists();
    }

    /** Newer mod loaders construct the mods before the window of the game. */
    static void windowExists() {
        if (Minecraft.getInstance() != null) {
            keepOnScreen(LoadingGames.isOpen());
        }
    }

    public static void tick() {
        // The launcher notices the end of the loading earlier. This is for a loading screen that it
        // does not know, because the usual one is switched off or replaced.
        if (loadingFinished != null && Minecraft.getInstance().getOverlay() == null) {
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
     * would happen on every click on it, so the panel decides then, see window.rs.
     */
    private static void keepOnScreen(boolean stay) {
        var window = Minecraft.getInstance().getWindow();
        if (stay != staysOnScreen && window != null) {
            staysOnScreen = stay;
            // Mods are constructed outside of the main thread, but on Windows this only sets a flag.
            GLFW.glfwSetWindowAttrib(window.getWindow(), GLFW.GLFW_AUTO_ICONIFY, stay ? GLFW.GLFW_FALSE : GLFW.GLFW_TRUE);
        }
    }
}
