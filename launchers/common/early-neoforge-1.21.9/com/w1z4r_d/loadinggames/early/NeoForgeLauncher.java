package com.w1z4r_d.loadinggames.early;

import java.nio.file.Path;
import java.util.ConcurrentModificationException;
import java.util.List;
import net.neoforged.fml.ModLoader;
import net.neoforged.fml.loading.FMLLoader;
import net.neoforged.fml.loading.FMLPaths;
import net.neoforged.fml.loading.progress.StartupNotificationManager;
import net.neoforged.neoforgespi.earlywindow.GraphicsBootstrapper;

/** Runs right before NeoForge creates its loading window. */
public final class NeoForgeLauncher extends EarlyWindowLauncher implements GraphicsBootstrapper {
    @Override
    public String name() {
        return "loadinggames";
    }

    @Override
    public void bootstrap(String[] arguments) {
        var loader = FMLLoader.getCurrentOrNull();
        if (loader != null && loader.getDist().isClient()) {
            start();
        }
    }

    @Override
    public Path gameDir() {
        return FMLPaths.GAMEDIR.get();
    }

    @Override
    public Path configDir() {
        return FMLPaths.CONFIGDIR.get();
    }

    @Override
    List<Bar> bars() {
        return StartupNotificationManager.getCurrentProgress().stream()
                .map(bar -> new Bar(bar.name(), bar.label().getText(), bar.current(), bar.steps(), bar.progress()))
                .toList();
    }

    @Override
    boolean failed() {
        try {
            return ModLoader.hasErrors();
        } catch (ConcurrentModificationException e) {
            return false; // The list is being filled right now, the next poll will see it.
        }
    }
}
