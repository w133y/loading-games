package com.w1z4r_d.loadinggames;

import com.mojang.blaze3d.platform.Window;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.screens.Overlay;
import org.lwjgl.glfw.GLFW;
import org.lwjgl.sdl.SDLHints;

/** What is called differently in other versions. For 26.1 and newer. */
final class Game {
    /** 26.4 shows its window some time after the constructor. */
    static final boolean SHOWS_WINDOW_LATER = exists(Window.class, "show", void.class);
    /** Minecraft uses SDL since 26.3 and GLFW before. */
    private static final boolean USES_SDL = Game.class.getClassLoader().getResource("org/lwjgl/sdl/SDLHints.class") != null;
    private static final MethodHandle OVERLAY = overlay();

    private Game() {}

    static boolean isLoading() {
        try {
            return (Overlay) OVERLAY.invokeExact(Minecraft.getInstance()) != null;
        } catch (Throwable e) {
            throw new IllegalStateException(e);
        }
    }

    /** Does the same as F11. The option takes the window with it. */
    static void switchFullScreen() {
        var options = Minecraft.getInstance().options;
        options.fullscreen().set(!options.fullscreen().get());
        options.save();
    }

    /** Whether a full screen game minimizes itself when it loses the keyboard. */
    static void minimizeOnFocusLoss(Window window, boolean minimize) {
        if (USES_SDL) {
            SDLHints.SDL_SetHint(SDLHints.SDL_HINT_VIDEO_MINIMIZE_ON_FOCUS_LOSS, minimize ? "auto" : "0");
        } else {
            var flag = minimize ? GLFW.GLFW_TRUE : GLFW.GLFW_FALSE;
            GLFW.glfwSetWindowAttrib(window.handle(), GLFW.GLFW_AUTO_ICONIFY, flag);
            // 26.2 also shows the window that the mod loader has opened long ago, and would take the
            // keyboard from the panel with that.
            GLFW.glfwSetWindowAttrib(window.handle(), GLFW.GLFW_FOCUS_ON_SHOW, flag);
        }
    }

    /** 26.2 has moved the loading screen from Minecraft to Gui. */
    private static MethodHandle overlay() {
        var lookup = MethodHandles.lookup();
        try {
            if (exists(Minecraft.class, "getOverlay", Overlay.class)) {
                return lookup.findVirtual(Minecraft.class, "getOverlay", MethodType.methodType(Overlay.class));
            }
            return MethodHandles.filterArguments(
                    lookup.findVirtual(Gui.class, "overlay", MethodType.methodType(Overlay.class)), 0,
                    lookup.findGetter(Minecraft.class, "gui", Gui.class));
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    private static boolean exists(Class<?> type, String method, Class<?> result) {
        try {
            return type.getMethod(method).getReturnType() == result;
        } catch (NoSuchMethodException e) {
            return false;
        }
    }
}
