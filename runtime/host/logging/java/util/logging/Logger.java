package java.util.logging;

import java.util.function.Supplier;

/** Discards every message. */
public class Logger {
    public static final String GLOBAL_LOGGER_NAME = "global";

    private final String name;

    protected Logger(String name, String bundle) { this.name = name; }

    public static Logger getLogger(String name) { return new Logger(name, null); }
    public static Logger getAnonymousLogger() { return new Logger(null, null); }
    public static Logger getGlobal() { return getLogger(GLOBAL_LOGGER_NAME); }

    public String getName() { return name; }
    public Level getLevel() { return Level.OFF; }
    public void setLevel(Level level) {}
    public boolean isLoggable(Level level) { return false; }

    public void log(Level level, String message) {}
    public void log(Level level, Supplier<String> message) {}
    public void log(Level level, String message, Object value) {}
    public void log(Level level, String message, Object[] values) {}
    public void log(Level level, String message, Throwable cause) {}
    public void log(Level level, Throwable cause, Supplier<String> message) {}
    public void severe(String message) {}
    public void warning(String message) {}
    public void info(String message) {}
    public void config(String message) {}
    public void fine(String message) {}
    public void finer(String message) {}
    public void finest(String message) {}
}
