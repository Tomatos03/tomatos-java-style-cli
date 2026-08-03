class A {
    void f(
            String matched,
            String header,
            Object ex
    ) {
        if (matched == null) {
            work();
        }
        return header != null
                       && header.startsWith(
                               TOKEN_PREFIX
                       );
        if (
                ex instanceof SomeLongType
                    || ex instanceof AnotherLongType
        ) {
            work();
        }
    }
}
