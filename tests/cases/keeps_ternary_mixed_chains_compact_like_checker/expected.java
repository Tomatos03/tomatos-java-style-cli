class A {
    int f() {
        return cond ? foo().bar().baz() : qux().quux().corge();
    }
}
