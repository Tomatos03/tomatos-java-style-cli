class A {
    boolean m(Object o) {
        return o instanceof String s && o instanceof Long l && o instanceof Integer i
                       && s.length() > 0 && l.longValue() > 0 && i.intValue() > 0;
    }
}
