package com.w1z4r_d.loadinggames.early;

import com.w1z4r_d.loadinggames.games.BundledFiles;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import java.io.IOException;
import java.util.List;
import java.util.Map;
import net.minecraftforge.fml.loading.FMLLoader;
import net.minecraftforge.fml.loading.FMLPaths;
import net.minecraftforge.fml.loading.moddiscovery.AbstractModProvider;
import net.minecraftforge.forgespi.locating.IModLocator;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * The first thing in this jar that Forge calls, a moment after it has opened its window. Forge does
 * not look for mods inside a jar that it has already loaded for its early services, so the regular
 * mod inside, packed the usual Jar-in-Jar way, is handed over here.
 */
public final class ModLocator extends AbstractModProvider implements IModLocator {
    private static final Logger LOGGER = LoggerFactory.getLogger("LoadingGames");

    private final boolean client = FMLLoader.getDist().isClient();

    @Override
    public String name() {
        return "loadinggames";
    }

    @Override
    public void initArguments(Map<String, ?> arguments) {
        if (client && EarlyWindowLauncher.opensWindow(FMLLoader.launcherHandlerName())) {
            new ForgeLauncher().start();
            LoadingGames.windowShown();
        }
    }

    @Override
    public List<ModFileOrException> scanMods() {
        if (!client) {
            return List.of();
        }
        try {
            return List.of(createMod(BundledFiles.unpack(
                    FMLPaths.GAMEDIR.get(), "/META-INF/jarjar/loadinggames-mod.jar", "loadinggames-mod", ".jar")));
        } catch (IOException e) {
            // Without the inner mod the panel still closes, see EarlyWindowLauncher.
            LOGGER.error("Could not unpack the inner mod", e);
            return List.of();
        }
    }
}
