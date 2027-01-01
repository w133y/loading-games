package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.early.EarlyWindowLauncher;
import net.minecraft.client.Minecraft;
import net.minecraftforge.client.event.ScreenEvent;
import net.minecraftforge.common.MinecraftForge;
import net.minecraftforge.event.TickEvent;
import net.minecraftforge.eventbus.api.EventPriority;
import net.minecraftforge.fml.common.Mod;

/** ModLocator hands the mod over only on the client. */
@Mod("loadinggames")
public final class LoadingGamesMod {
    public LoadingGamesMod() {
        LoadingGamesClient.start(EarlyWindowLauncher::loadingFinished);
        var events = MinecraftForge.EVENT_BUS;
        events.addListener(EventPriority.HIGHEST, (ScreenEvent.Opening event) -> EarlyWindowLauncher.checkProgress());
        events.addListener(EventPriority.HIGHEST, LoadingGamesMod::beforeInit);
        events.addListener(LoadingGamesMod::onInit);
        events.addListener((ScreenEvent.Closing event) -> LoadingGamesClient.screenClosed(event.getScreen()));
        events.addListener((TickEvent.ClientTickEvent event) -> LoadingGamesClient.tick());
    }

    /**
     * Minecraft 1.20.1 opens the title screen behind the loading screen and only sets it up once more
     * in the end. Forge has completed its bar by then, but NeoForge for 1.20.1 keeps it for longer.
     * Forge sends no such events before the mods are loaded, so this one is always the last.
     */
    private static void beforeInit(ScreenEvent.Init.Pre event) {
        if (Minecraft.getInstance().getOverlay() != null) {
            EarlyWindowLauncher.loadingFinished();
        }
    }

    private static void onInit(ScreenEvent.Init.Post event) {
        var icon = LoadingGamesClient.icon(event.getScreen());
        if (icon != null) {
            event.addListener(icon);
        }
    }
}
