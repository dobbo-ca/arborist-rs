;;;; constructs
#| block #| nested |# comment |#
(in-package #:cl-user)

(defpackage :demo
  (:use :cl)
  (:export #:run))

(defmacro with-twice ((var form) &body body)
  `(let ((,var (* 2 ,form))) ,@body))

(defun run (x &optional (y 1) &rest r &key z &aux w)
