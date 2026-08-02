class A {
    List<? extends Foo> a;
    Map<?, ?> b;
    void f() {
        boolean v = a > (b);
        boolean w = c < d && e > f;
    }
}
