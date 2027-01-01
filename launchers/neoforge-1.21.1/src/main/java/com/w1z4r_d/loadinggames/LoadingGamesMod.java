package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.early.EarlyWindowLauncher;
import net.minecraft.client.Minecraft;
import net.neoforged.api.distmarker.Dist;
import net.neoforged.bus.api.EventPriority;
import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.client.event.ClientTickEvent;
import net.neoforged.neoforge.client.event.RegisterParticleProvidersEvent;
import net.neoforged.neoforge.client.event.ScreenEvent;
import net.neoforged.neoforge.common.NeoForge;

@Mod(value = "loadinggames", dist = Dist.CLIENT)
public final class LoadingGamesMod {
    public LoadingGamesMod(IEventBus modEvents) {
        LoadingGamesClient.start(EarlyWindowLauncher::loadingFinished);
        // One of the first events after the game has got its window.
        modEvents.addListener((RegisterParticleProvidersEvent event) -> LoadingGamesClient.windowExists());
        var events = NeoForge.EVENT_BUS;
        events.addListener(EventPriority.HIGHEST, LoadingGamesMod::onOpening);
        events.addListener(LoadingGamesMod::onInit);
        events.addListener((ScreenEvent.Closing event) -> LoadingGamesClient.screenClosed(event.getScreen()));
        events.addListener((ClientTickEvent.Post event) -> LoadingGamesClient.tick());
    }

    /**
     * The first screen opens in the same moment when the loading screen starts to disappear, and the
     * panel has to fade out together with it. The next tick would be too late: in a big modpack the
     * first screen takes a noticeable part of a second to open.
     */
    private static void onOpening(ScreenEvent.Opening event) {
        if (Minecraft.getInstance().isGameLoadFinished()) {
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
