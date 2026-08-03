class T {
    public static String getUserType() {
        UserContext c = get();
        return c != null ? c.getUserType() : null;
    }
}
