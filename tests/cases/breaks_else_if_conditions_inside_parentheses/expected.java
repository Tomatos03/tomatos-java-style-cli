class A {
    void m(Exception ex) {
        if (ex instanceof TimeoutException || ex instanceof ConnectException) {
            work();
        } else if (ex instanceof TimeoutException || ex instanceof ConnectException) {
            work();
        } else if (
                ex instanceof TimeoutException || ex instanceof ConnectException
                           || ex instanceof java.io.IOException
        ) {
            work();
        }
    }
}
