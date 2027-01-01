package com.w1z4r_d.loadinggames;

import com.mojang.blaze3d.platform.Window;
import net.minecraft.client.Minecraft;
import org.lwjgl.glfw.GLFW;

/** What is called differently in other versions. For 1.18.2 to 1.21.8. */
final class Game {
    /** The constructor of Minecraft's window already shows it. */
    static final boolean SHOWS_WINDOW_LATER = false;

    private Game() {}

    static boolean isLoading() {
        return Minecraft.getInstance().getOverlay() != null;
    }

    /** Does the same as F11. The option takes the window with it. */
    static void switchFullScreen() {
        var minecraft = Minecraft.getInstance();
        var options = minecraft.options;
        try {
            options.fullscreen().set(!options.fullscreen().get());
            options.save();
        } catch (NoSuchMethodError e) {
            minecraft.getWindow().toggleFullScreen(); // 1.18.2 has another kind of options.
        }
    }

    /** Whether a full screen game minimizes itself when it loses the keyboard. */
    static void minimizeOnFocusLoss(Window window, boolean minimize) {
        // Mods are constructed outside of the main thread, but on Windows this only sets a flag.
        GLFW.glfwSetWindowAttrib(
                window.getWindow(), GLFW.GLFW_AUTO_ICONIFY, minimize ? GLFW.GLFW_TRUE : GLFW.GLFW_FALSE);
    }
}
