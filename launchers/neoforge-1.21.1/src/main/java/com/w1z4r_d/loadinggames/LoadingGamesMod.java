package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.early.NeoForgeLauncher;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.TitleScreen;
import net.neoforged.api.distmarker.Dist;
import net.neoforged.bus.api.EventPriority;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.client.event.ClientTickEvent;
import net.neoforged.neoforge.client.event.ScreenEvent;
import net.neoforged.neoforge.common.NeoForge;
import org.lwjgl.glfw.GLFW;

/** Tells the games that the loading is over and lets the player open the minigame again. */
@Mod(value = "loadinggames", dist = Dist.CLIENT)
public final class LoadingGamesMod {
    private static boolean finished;
    private static boolean staysOnScreen;

    public LoadingGamesMod() {
        keepOnScreen(LoadingGames.isOpen());
        NeoForge.EVENT_BUS.addListener(EventPriority.HIGHEST, LoadingGamesMod::onOpening);
        NeoForge.EVENT_BUS.addListener(LoadingGamesMod::onInit);
        NeoForge.EVENT_BUS.addListener(LoadingGamesMod::onClosing);
        NeoForge.EVENT_BUS.addListener(LoadingGamesMod::onTick);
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

    private static void onTick(ClientTickEvent.Post event) {
        if (staysOnScreen && !LoadingGames.isOpen()) {
            keepOnScreen(false);
        }
    }

    private static void onOpening(ScreenEvent.Opening event) {
        // The first screen opens right after NeoForge starts to hide its loading screen, and the
        // panel has to fade out together with it. The next tick would be too late: in a big modpack
        // the first screen takes a noticeable part of a second to open.
        if (!finished && Minecraft.getInstance().isGameLoadFinished()) {
            finished = true;
            NeoForgeLauncher.loadingFinished();
        }
    }

    private static void onInit(ScreenEvent.Init.Post event) {
        if (event.getScreen() instanceof TitleScreen screen && LoadingGames.canReopen()) {
            event.addListener(new MinigameIcon(screen.width, screen.height));
        }
    }

    private static void onClosing(ScreenEvent.Closing event) {
        if (event.getScreen() instanceof TitleScreen) {
            LoadingGames.hide();
        }
    }
}
